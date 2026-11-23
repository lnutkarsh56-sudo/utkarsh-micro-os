//! Intel 8253/8254 Programmable Interval Timer (PIT) hardware driver.
//!
//! Configures PIT Channel 0 in Mode 3 (Square Wave Generator) to emit periodic
//! IRQ0 interrupts at a configurable frequency (default: 100 Hz = 10 ms/tick).

/// Base PIT oscillator frequency in Hz (1.193182 MHz).
pub const PIT_BASE_HZ: u32 = 1_193_182;

/// Minimum supported PIT interrupt frequency (1193182 / 65535 ≈ 19 Hz).
pub const PIT_MIN_HZ: u32 = 19;

/// Maximum practical educational tick frequency (1000 Hz = 1 ms/tick).
pub const PIT_MAX_HZ: u32 = 1_000;

/// Errors returned when validating PIT frequency configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PitError {
    /// Requested frequency is zero.
    ZeroFrequency,
    /// Requested frequency is outside `[PIT_MIN_HZ, PIT_MAX_HZ]`.
    OutOfRange {
        requested: u32,
        min: u32,
        max: u32,
    },
}

/// Computes the 16-bit PIT reload divisor for `target_hz`.
///
/// Pure function so it can be verified by both host unit tests and the kernel.
pub const fn compute_divisor(target_hz: u32) -> Result<u16, PitError> {
    if target_hz == 0 {
        return Err(PitError::ZeroFrequency);
    }
    if target_hz < PIT_MIN_HZ || target_hz > PIT_MAX_HZ {
        return Err(PitError::OutOfRange {
            requested: target_hz,
            min: PIT_MIN_HZ,
            max: PIT_MAX_HZ,
        });
    }
    let div = PIT_BASE_HZ / target_hz;
    Ok(div as u16)
}

/// Programs hardware PIT Channel 0 to generate periodic IRQ0 interrupts at `target_hz`.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub fn init_pit(target_hz: u32) -> Result<u16, PitError> {
    use crate::kernel::arch::outb;
    use crate::timer::clock::SYSTEM_CLOCK;

    const PIT_COMMAND_PORT: u16 = 0x43;
    const PIT_CHANNEL0_DATA: u16 = 0x40;
    // Channel 0 (00), Access lobyte/hibyte (11), Mode 3 square wave (011), Binary (0) = 0x36
    const MODE_3_SQUARE_WAVE: u8 = 0x36;

    let divisor = compute_divisor(target_hz)?;

    // SAFETY: Writing to I/O ports 0x43 and 0x40 programs the legacy PC/QEMU
    // 8254 PIT Channel 0 hardware timer. Caller runs in Ring-0 with interrupts
    // disabled during initialization so the 2-byte divisor sequence is atomic.
    unsafe {
        outb(PIT_COMMAND_PORT, MODE_3_SQUARE_WAVE);
        outb(PIT_CHANNEL0_DATA, (divisor & 0xFF) as u8);
        outb(PIT_CHANNEL0_DATA, ((divisor >> 8) & 0xFF) as u8);
    }

    SYSTEM_CLOCK.set_frequency_hz(target_hz);
    Ok(divisor)
}
