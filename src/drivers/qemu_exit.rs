//! QEMU `isa-debug-exit` device driver (I/O port `0xf4`).
//!
//! Allows the bare-metal kernel to terminate QEMU cleanly with a deterministic
//! exit code (`(code << 1) | 1`) after automated integration tests finish.

use crate::kernel::arch::{halt_forever, outl};

const QEMU_DEBUG_EXIT_PORT: u16 = 0xF4;

/// Standard exit codes passed to QEMU `isa-debug-exit`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QemuExitCode {
    /// QEMU exits with status `(0x10 << 1) | 1 = 33`.
    Success = 0x10,
    /// QEMU exits with status `(0x11 << 1) | 1 = 35`.
    Failure = 0x11,
}

/// Signals QEMU to exit via port `0xF4`, then halts if running on hardware without
/// the `isa-debug-exit` device.
pub fn exit_qemu(code: QemuExitCode) -> ! {
    // SAFETY: Writing to port 0xF4 triggers QEMU's `isa-debug-exit` device when
    // configured with `-device isa-debug-exit,iobase=0xf4,iosize=0x04`.
    unsafe {
        outl(QEMU_DEBUG_EXIT_PORT, code as u32);
    }
    halt_forever();
}
