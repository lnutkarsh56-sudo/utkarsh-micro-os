//! Utkarsh Micro-OS — Bare-Metal x86_64 Kernel Entry Point (Limine Bootloader).
//!
//! Boot Sequence:
//! 1. Limine loads our ELF64 higher-half kernel at `0xffffffff80000000` in 64-bit Long Mode.
//! 2. `_start` disables interrupts (`cli`), validates Limine Base Revision, and initializes
//!    COM1 UART (`0x3F8`) + Limine graphical framebuffer console.
//! 3. Inspects the real Limine physical memory map + HHDM offset and carves a 512 KiB
//!    kernel heap arena for `KERNEL_ALLOCATOR` (`BumpAllocator`).
//! 4. Installs custom 64-bit GDT + TSS (with IST1 Double Fault stack) and 256-entry IDT.
//! 5. Remaps dual 8259A PIC to vectors `32..=47`, configures Intel 8254 PIT Channel 0
//!    at 100 Hz (10 ms/tick), and unmasks IRQ0.
//! 6. Triggers a controlled `#BP` breakpoint check to prove IDT dispatch works.
//! 7. Runs the integrated CA-6 kernel verification suite (TC1–TC5) with real hardware
//!    timer preemption, context switches, synchronization, and dynamic quantum tracing.
//! 8. Exits QEMU cleanly via `isa-debug-exit` (`0xF4`) with pass/fail status.

#![no_std]
#![no_main]

use core::panic::PanicInfo;

use limine::memory_map::EntryType;
use limine::request::{
    FramebufferRequest, HhdmRequest, MemoryMapRequest, RequestsEndMarker, RequestsStartMarker,
};
use limine::BaseRevision;

use utkarsh_micro_os::drivers::framebuffer;
use utkarsh_micro_os::drivers::pic;
use utkarsh_micro_os::drivers::qemu_exit::{exit_qemu, QemuExitCode};
use utkarsh_micro_os::drivers::serial;
use utkarsh_micro_os::kernel::arch::{disable_interrupts, enable_interrupts, halt_forever};
use utkarsh_micro_os::kernel::demo::run_full_kernel_suite;
use utkarsh_micro_os::kernel::gdt;
use utkarsh_micro_os::kernel::idt;
use utkarsh_micro_os::kernel::log::log_banner;
use utkarsh_micro_os::memory::KERNEL_ALLOCATOR;
use utkarsh_micro_os::timer::pit;
use utkarsh_micro_os::{kerror, kinfo, ktrace, kwarn};

/// Target kernel heap size carved from real usable RAM discovered via Limine (512 KiB).
const KERNEL_HEAP_SIZE: usize = 512 * 1024;

/// Target hardware PIT interrupt frequency (50 Hz = 20 ms per tick).
/// Chosen so serial trace emission inside the IRQ0 preemption path stays far
/// below one tick period even at the minimum boundary quantum Q = 1 (avoiding
/// interrupt livelock under QEMU TCG emulation).
const PIT_TARGET_HZ: u32 = 50;

/// Fallback static BSS heap buffer used only if no usable Limine RAM region is large enough.
#[repr(align(4096))]
struct FallbackHeap([u8; KERNEL_HEAP_SIZE]);
static mut FALLBACK_HEAP: FallbackHeap = FallbackHeap([0; KERNEL_HEAP_SIZE]);

// --- Limine Bootloader Protocol Requests ---
// Placed into dedicated linker sections preserved by `linker.ld`.

#[used]
#[unsafe(link_section = ".requests_start_marker")]
static _START_MARKER: RequestsStartMarker = RequestsStartMarker::new();

#[used]
#[unsafe(link_section = ".requests")]
static BASE_REVISION: BaseRevision = BaseRevision::with_revision(2);

#[used]
#[unsafe(link_section = ".requests")]
static FRAMEBUFFER_REQUEST: FramebufferRequest = FramebufferRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
static MEMORY_MAP_REQUEST: MemoryMapRequest = MemoryMapRequest::new();

#[used]
#[unsafe(link_section = ".requests")]
static HHDM_REQUEST: HhdmRequest = HhdmRequest::new();

#[used]
#[unsafe(link_section = ".requests_end_marker")]
static _END_MARKER: RequestsEndMarker = RequestsEndMarker::new();

/// Bare-metal kernel entry point invoked directly by the Limine bootloader.
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    disable_interrupts();

    // 1. Initialize COM1 serial port immediately for earliest possible diagnostics.
    serial::init();

    // 2. Initialize Limine linear framebuffer console if provided by firmware/QEMU.
    let mut fb_desc: Option<(u64, u64, u16)> = None;
    if let Some(fb_resp) = FRAMEBUFFER_REQUEST.get_response() {
        if let Some(fb) = fb_resp.framebuffers().next() {
            fb_desc = Some((fb.width(), fb.height(), fb.bpp()));
            framebuffer::init_from_limine(&fb);
        }
    }

    log_banner(format_args!(
        "=================================================================="
    ));
    log_banner(format_args!(
        "  UTKARSH MICRO-OS v0.1.0  |  x86_64 Bare-Metal Rust Kernel (CA-6)"
    ));
    log_banner(format_args!(
        "  Specialization: Round Robin Scheduler with Dynamic Time Quantum "
    ));
    log_banner(format_args!(
        "=================================================================="
    ));

    // 3. Verify Limine bootloader base revision compatibility.
    if !BASE_REVISION.is_supported() {
        kerror!("BOOT", "Limine base revision is NOT supported!");
        exit_qemu(QemuExitCode::Failure);
    }
    kinfo!("BOOT", "Limine protocol verified (x86_64 Long Mode active)");
    if let Some((w, h, bpp)) = fb_desc {
        kinfo!("VIDEO", "Limine framebuffer active: {}x{} @ {}bpp", w, h, bpp);
    } else {
        kwarn!("VIDEO", "No framebuffer available; running serial-only console");
    }

    // 4. Discover real usable physical RAM via Limine MemoryMap + HHDM and init BumpAllocator.
    init_kernel_heap_from_limine();

    // 5. Install GDT + TSS (with IST1 Double Fault stack) and 256-entry IDT.
    gdt::init();
    kinfo!("ARCH", "GDT + 64-bit TSS loaded (IST1 Double Fault stack armed)");
    idt::init();
    kinfo!("ARCH", "IDT loaded (256 vectors, CPU exceptions + IRQ0..15)");

    // 6. Verify IDT exception dispatch using a safe software breakpoint (`int3`).
    // SAFETY: Vector 3 (`#BP`) is installed in the IDT and returns cleanly via `iretq`.
    unsafe {
        core::arch::asm!("int3", options(nomem, nostack));
    }

    // 7. Remap dual 8259A PIC to vectors 32..=47 and configure 8254 PIT at 100 Hz.
    pic::init_and_remap();
    kinfo!("PIC", "8259A PIC remapped: Master=32..39, Slave=40..47");

    match pit::init_pit(PIT_TARGET_HZ) {
        Ok(divisor) => {
            kinfo!(
                "TIMER",
                "Intel 8254 PIT Channel 0 programmed: {} Hz (divisor={})",
                PIT_TARGET_HZ,
                divisor
            );
            ktrace!("BOOT_OK|arch=x86_64|bootloader=limine|pit_hz={}|divisor={}", PIT_TARGET_HZ, divisor);
        }
        Err(e) => {
            kerror!("TIMER", "Failed to initialize PIT: {:?}", e);
            exit_qemu(QemuExitCode::Failure);
        }
    }

    // Unmask IRQ0 (hardware PIT timer) and enable CPU interrupts briefly to verify ticks.
    pic::unmask_irq(0);
    enable_interrupts();
    let start_tick = utkarsh_micro_os::timer::clock::SYSTEM_CLOCK.now();
    while utkarsh_micro_os::timer::clock::SYSTEM_CLOCK.now() < start_tick + 2 {
        core::hint::spin_loop();
    }
    kinfo!(
        "TIMER",
        "Hardware PIT IRQ0 verified live (ticks observed: {})",
        utkarsh_micro_os::timer::clock::SYSTEM_CLOCK.now()
    );

    // 8. Execute full integrated CA-6 kernel verification suite (TC1–TC5).
    let passed = run_full_kernel_suite();
    disable_interrupts();

    if passed {
        kinfo!(
            "KERNEL",
            "ALL BARE-METAL KERNEL VERIFICATION TESTS PASSED (TC1-TC5)"
        );
        ktrace!("SUITE_RESULT|status=PASS");
        exit_qemu(QemuExitCode::Success);
    } else {
        kerror!("KERNEL", "ONE OR MORE KERNEL VERIFICATION TESTS FAILED");
        ktrace!("SUITE_RESULT|status=FAIL");
        exit_qemu(QemuExitCode::Failure);
    }
}

/// Discovers usable physical memory from Limine's memory map + HHDM offset and
/// initializes the global kernel [`BumpAllocator`].
fn init_kernel_heap_from_limine() {
    let hhdm_offset = HHDM_REQUEST
        .get_response()
        .map(|r| r.offset())
        .unwrap_or(0);

    let mut chosen_region: Option<(u64, u64)> = None;
    let mut usable_regions: usize = 0;
    let mut total_usable_bytes: u64 = 0;

    if let Some(mmap) = MEMORY_MAP_REQUEST.get_response() {
        for entry in mmap.entries() {
            if entry.entry_type == EntryType::USABLE {
                usable_regions += 1;
                total_usable_bytes = total_usable_bytes.saturating_add(entry.length);
                // Prefer a usable region above 1 MiB with plenty of room for our 512 KiB heap.
                if chosen_region.is_none()
                    && entry.base >= 0x10_0000
                    && entry.length >= (KERNEL_HEAP_SIZE as u64) + 0x1000
                {
                    chosen_region = Some((entry.base, entry.length));
                }
            }
        }
    }

    kinfo!(
        "MEM",
        "Limine memory map: {} usable regions, {} MiB total usable RAM (HHDM={:#x})",
        usable_regions,
        total_usable_bytes / (1024 * 1024),
        hhdm_offset
    );

    if let (Some((phys_base, _len)), true) = (chosen_region, hhdm_offset != 0) {
        let virt_start = (phys_base + hhdm_offset) as usize;
        // SAFETY: Limine maps all USABLE physical memory linearly at `hhdm_offset + phys`.
        // We exclusively reserve `[virt_start, virt_start + KERNEL_HEAP_SIZE)` for our kernel heap.
        unsafe {
            KERNEL_ALLOCATOR
                .init(virt_start, KERNEL_HEAP_SIZE)
                .expect("init kernel heap from Limine RAM");
        }
        kinfo!(
            "MEM",
            "BumpAllocator initialized in Limine RAM: phys={:#x} virt={:#x} size={} KiB",
            phys_base,
            virt_start,
            KERNEL_HEAP_SIZE / 1024
        );
    } else {
        // SAFETY: `FALLBACK_HEAP` is a dedicated static 4 KiB-aligned kernel BSS buffer
        // initialized once during single-core boot with interrupts disabled.
        let fallback_start = unsafe { (&raw mut FALLBACK_HEAP.0) as usize };
        unsafe {
            KERNEL_ALLOCATOR
                .init(fallback_start, KERNEL_HEAP_SIZE)
                .expect("init kernel heap from fallback BSS");
        }
        kwarn!(
            "MEM",
            "BumpAllocator initialized in static BSS fallback: virt={:#x} size={} KiB",
            fallback_start,
            KERNEL_HEAP_SIZE / 1024
        );
    }
}

/// Kernel panic handler required for `#![no_std]` bare-metal execution.
#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    disable_interrupts();
    kerror!("PANIC", "KERNEL PANIC: {}", info);
    ktrace!("SUITE_RESULT|status=PANIC");
    exit_qemu(QemuExitCode::Failure);
}

#[allow(dead_code)]
fn _keep_halt_linked() -> ! {
    halt_forever()
}
