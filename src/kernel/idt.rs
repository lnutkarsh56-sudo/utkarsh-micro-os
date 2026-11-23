//! x86_64 Interrupt Descriptor Table (IDT), CPU Exception Handlers, and Hardware IRQ0 Stub.
//!
//! Uses `core::arch::naked_asm!` wrappers so the kernel builds cleanly without
//! requiring unstable `abi_x86_interrupt` features while maintaining exact
//! System V AMD64 16-byte stack alignment across interrupts.

use core::mem::size_of;

use crate::drivers::pic::{self, PIC1_OFFSET};
use crate::drivers::qemu_exit::{exit_qemu, QemuExitCode};
use crate::kernel::gdt::{DOUBLE_FAULT_IST_INDEX, KERNEL_CODE_SELECTOR};

/// Hardware vector assigned to PIT Timer IRQ0 after 8259A PIC remapping.
pub const IRQ0_TIMER_VECTOR: usize = PIC1_OFFSET as usize;

#[repr(C)]
#[derive(Clone, Copy)]
struct IdtEntry {
    offset_low: u16,
    selector: u16,
    ist: u8,
    type_attr: u8,
    offset_mid: u16,
    offset_high: u32,
    reserved: u32,
}

impl IdtEntry {
    const fn missing() -> Self {
        Self {
            offset_low: 0,
            selector: 0,
            ist: 0,
            type_attr: 0,
            offset_mid: 0,
            offset_high: 0,
            reserved: 0,
        }
    }

    fn set_handler(&mut self, handler_addr: u64, ist: u8) {
        self.offset_low = (handler_addr & 0xFFFF) as u16;
        self.selector = KERNEL_CODE_SELECTOR;
        self.ist = ist & 0x7;
        // Present=1, DPL=0, 64-bit Interrupt Gate (0xE) -> automatically clears IF on entry
        self.type_attr = 0x8E;
        self.offset_mid = ((handler_addr >> 16) & 0xFFFF) as u16;
        self.offset_high = ((handler_addr >> 32) & 0xFFFF_FFFF) as u32;
        self.reserved = 0;
    }
}

#[repr(C, align(16))]
struct IdtTable {
    entries: [IdtEntry; 256],
}

static mut IDT: IdtTable = IdtTable {
    entries: [IdtEntry::missing(); 256],
};

#[repr(C, packed)]
struct DescriptorTablePointer {
    limit: u16,
    base: u64,
}

/// Initializes all exception and hardware IRQ entries in the 256-entry IDT
/// and executes `lidt`.
pub fn init() {
    // SAFETY: Executed once during single-core early boot with interrupts disabled.
    unsafe {
        IDT.entries[0].set_handler(exc_divide_error_stub as *const () as u64, 0);
        IDT.entries[3].set_handler(exc_breakpoint_stub as *const () as u64, 0);
        IDT.entries[6].set_handler(exc_invalid_opcode_stub as *const () as u64, 0);
        IDT.entries[8].set_handler(
            exc_double_fault_stub as *const () as u64,
            DOUBLE_FAULT_IST_INDEX,
        );
        IDT.entries[13].set_handler(exc_gpf_stub as *const () as u64, 0);
        IDT.entries[14].set_handler(exc_page_fault_stub as *const () as u64, 0);

        // Hardware IRQ0 (PIT Timer) -> vector 32
        IDT.entries[IRQ0_TIMER_VECTOR].set_handler(irq0_timer_stub as *const () as u64, 0);

        // Safely acknowledge any other PIC hardware IRQs (vectors 33..=47)
        for entry in &mut IDT.entries[(IRQ0_TIMER_VECTOR + 1)..=(IRQ0_TIMER_VECTOR + 15)] {
            entry.set_handler(irq_spurious_stub as *const () as u64, 0);
        }

        let idtr = DescriptorTablePointer {
            limit: (size_of::<IdtTable>() - 1) as u16,
            base: (&raw const IDT) as u64,
        };

        core::arch::asm!(
            "lidt [{idtr}]",
            idtr = in(reg) &idtr,
            options(readonly, nostack, preserves_flags)
        );
    }
}

/// Hardware IRQ0 (PIT Timer) assembly entry stub.
///
/// Saves all 9 System V AMD64 caller-saved registers (aligning RSP to 16 bytes
/// before `call`), invokes `crate::kernel::runtime::on_pit_irq0`, restores all
/// caller-saved registers, and returns via `iretq`.
#[unsafe(naked)]
extern "C" fn irq0_timer_stub() {
    core::arch::naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "call {handler}",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "iretq",
        handler = sym crate::kernel::runtime::on_pit_irq0,
    );
}

#[unsafe(naked)]
extern "C" fn irq_spurious_stub() {
    core::arch::naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "call {handler}",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "iretq",
        handler = sym spurious_irq_rust_handler,
    );
}

extern "C" fn spurious_irq_rust_handler() {
    pic::end_of_interrupt(7);
}

#[unsafe(naked)]
extern "C" fn exc_breakpoint_stub() {
    core::arch::naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "call {handler}",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "iretq",
        handler = sym breakpoint_rust_handler,
    );
}

extern "C" fn breakpoint_rust_handler() {
    crate::kinfo!("IDT", "Handled CPU Breakpoint (#BP) exception cleanly");
}

#[unsafe(naked)]
extern "C" fn exc_divide_error_stub() {
    core::arch::naked_asm!(
        "mov rdi, 0",
        "mov rsi, [rsp]",
        "call {handler}",
        handler = sym fatal_exception_handler,
    );
}

#[unsafe(naked)]
extern "C" fn exc_invalid_opcode_stub() {
    core::arch::naked_asm!(
        "mov rdi, 6",
        "mov rsi, [rsp]",
        "call {handler}",
        handler = sym fatal_exception_handler,
    );
}

#[unsafe(naked)]
extern "C" fn exc_double_fault_stub() {
    core::arch::naked_asm!(
        "mov rdi, 8",
        "mov rsi, [rsp + 8]",
        "call {handler}",
        handler = sym fatal_exception_handler,
    );
}

#[unsafe(naked)]
extern "C" fn exc_gpf_stub() {
    core::arch::naked_asm!(
        "mov rdi, 13",
        "mov rsi, [rsp + 8]",
        "mov rdx, [rsp]",
        "call {handler}",
        handler = sym fatal_exception_with_code_handler,
    );
}

#[unsafe(naked)]
extern "C" fn exc_page_fault_stub() {
    core::arch::naked_asm!(
        "mov rdi, 14",
        "mov rsi, [rsp + 8]",
        "mov rdx, [rsp]",
        "call {handler}",
        handler = sym page_fault_rust_handler,
    );
}

extern "C" fn fatal_exception_handler(vector: u64, rip: u64) -> ! {
    crate::kerror!(
        "CPU",
        "FATAL CPU EXCEPTION vector={} at RIP={:#018x}",
        vector,
        rip
    );
    exit_qemu(QemuExitCode::Failure);
}

extern "C" fn fatal_exception_with_code_handler(vector: u64, rip: u64, error_code: u64) -> ! {
    crate::kerror!(
        "CPU",
        "FATAL CPU EXCEPTION vector={} err={:#x} at RIP={:#018x}",
        vector,
        error_code,
        rip
    );
    exit_qemu(QemuExitCode::Failure);
}

extern "C" fn page_fault_rust_handler(vector: u64, rip: u64, error_code: u64) -> ! {
    let cr2: u64;
    // SAFETY: Reading CR2 in Ring-0 retrieves the faulting linear address.
    unsafe {
        core::arch::asm!("mov {}, cr2", out(reg) cr2, options(nomem, nostack, preserves_flags));
    }
    crate::kerror!(
        "CPU",
        "FATAL PAGE FAULT vector={} err={:#x} CR2={:#018x} RIP={:#018x}",
        vector,
        error_code,
        cr2,
        rip
    );
    exit_qemu(QemuExitCode::Failure);
}
