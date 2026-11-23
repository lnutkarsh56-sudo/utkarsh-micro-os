//! Low-level x86_64 architecture primitives (port I/O, interrupts, CPU halt, TSC).
//!
//! All `unsafe` inline assembly in this module is isolated behind small,
//! documented Ring-0 helper functions.

/// Writes a byte `value` to x86 I/O port `port`.
///
/// # Safety
/// Caller must ensure `port` is a valid hardware I/O port for the current target
/// and that writing `value` does not violate device or memory invariants.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
#[inline]
pub unsafe fn outb(port: u16, value: u8) {
    core::arch::asm!(
        "out dx, al",
        in("dx") port,
        in("al") value,
        options(nomem, nostack, preserves_flags)
    );
}

/// Reads a byte from x86 I/O port `port`.
///
/// # Safety
/// Caller must ensure reading `port` has no unintended destructive side effects.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
#[inline]
pub unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    core::arch::asm!(
        "in al, dx",
        out("al") value,
        in("dx") port,
        options(nomem, nostack, preserves_flags)
    );
    value
}

/// Writes a 32-bit doubleword `value` to x86 I/O port `port`.
///
/// # Safety
/// Caller must ensure `port` accepts 32-bit I/O writes (e.g., QEMU `isa-debug-exit`).
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
#[inline]
pub unsafe fn outl(port: u16, value: u32) {
    core::arch::asm!(
        "out dx, eax",
        in("dx") port,
        in("eax") value,
        options(nomem, nostack, preserves_flags)
    );
}

/// Small I/O delay (~1–4 microseconds) by writing to unused POST diagnostic port `0x80`.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
#[inline]
pub fn io_wait() {
    // SAFETY: Port 0x80 is the standard PC POST diagnostic port used for legacy PIC delays.
    unsafe { outb(0x80, 0) };
}

/// Disables maskable hardware interrupts (`cli`).
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
#[inline]
pub fn disable_interrupts() {
    // SAFETY: Ring-0 kernel instruction.
    unsafe { core::arch::asm!("cli", options(nomem, nostack)) };
}

/// Enables maskable hardware interrupts (`sti`).
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
#[inline]
pub fn enable_interrupts() {
    // SAFETY: Ring-0 kernel instruction; IDT and PIC must be configured prior to calling.
    unsafe { core::arch::asm!("sti", options(nomem, nostack)) };
}

/// Returns `true` if CPU interrupt flag (`IF`, bit 9 of `RFLAGS`) is currently set.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
#[inline]
pub fn interrupts_enabled() -> bool {
    let rflags: u64;
    // SAFETY: Reading RFLAGS via `pushfq; pop` uses the current kernel stack
    // transiently and leaves flags unchanged.
    unsafe {
        core::arch::asm!(
            "pushfq",
            "pop {0}",
            out(reg) rflags,
            options(preserves_flags)
        );
    }
    (rflags & (1 << 9)) != 0
}

/// Halts the CPU until the next hardware interrupt arrives (`hlt`).
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
#[inline]
pub fn halt_once() {
    // SAFETY: Ring-0 `hlt` pauses execution until an interrupt wakes the CPU.
    unsafe { core::arch::asm!("hlt", options(nomem, nostack, preserves_flags)) };
}

/// Permanently disables interrupts and halts the CPU.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub fn halt_forever() -> ! {
    disable_interrupts();
    loop {
        halt_once();
    }
}

/// Reads the x86_64 Time Stamp Counter (`rdtsc`) for fine-grained cycle telemetry.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
#[inline]
pub fn rdtsc() -> u64 {
    let low: u32;
    let high: u32;
    // SAFETY: `rdtsc` is a non-privileged read-only timestamp counter instruction.
    unsafe {
        core::arch::asm!(
            "rdtsc",
            out("eax") low,
            out("edx") high,
            options(nomem, nostack, preserves_flags)
        );
    }
    ((high as u64) << 32) | (low as u64)
}
