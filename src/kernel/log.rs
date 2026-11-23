//! Structured kernel logging and machine-parseable scheduler trace output.
//!
//! - `kinfo!`, `kwarn!`, `kerror!`, `kdebug!` write formatted structured logs
//!   with `[TICK=...][LEVEL][SUBSYS]` prefixes to both COM1 serial and the
//!   Limine graphical framebuffer.
//! - `ktrace!` writes high-speed pipe-delimited `TRACE|...` records directly to
//!   COM1 serial for deterministic parsing by `scripts/analyze_traces.py`.

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
use core::fmt;

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
use crate::drivers::{framebuffer, serial};
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
use crate::timer::clock::SYSTEM_CLOCK;

/// Log severity levels for kernel diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
    Debug,
}

impl LogLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERR ",
            LogLevel::Debug => "DBG ",
        }
    }

    pub const fn fb_color(self) -> u32 {
        match self {
            LogLevel::Info => 0x0093_C5FD,  // soft sky blue
            LogLevel::Warn => 0x00FD_E047,  // amber yellow
            LogLevel::Error => 0x00F8_7171, // coral red
            LogLevel::Debug => 0x00A7_F3D0, // mint green
        }
    }
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub fn log_structured(level: LogLevel, subsystem: &str, args: fmt::Arguments<'_>) {
    let tick = SYSTEM_CLOCK.now();
    serial::write_fmt(format_args!(
        "[TICK={:05}][{}][{:6}] {}\n",
        tick,
        level.as_str(),
        subsystem,
        args
    ));
    framebuffer::write_fmt_colored(
        level.fb_color(),
        format_args!(
            "[{:05}][{}][{}] {}\n",
            tick,
            level.as_str(),
            subsystem,
            args
        ),
    );
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub fn log_banner(args: fmt::Arguments<'_>) {
    serial::write_fmt(format_args!("{}\n", args));
    framebuffer::write_fmt_colored(0x0038_BDF8, format_args!("{}\n", args));
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub fn log_trace(args: fmt::Arguments<'_>) {
    serial::write_fmt(format_args!("TRACE|{}\n", args));
}

/// Emits an `INFO`-level kernel log line.
#[macro_export]
macro_rules! kinfo {
    ($subsys:expr, $($arg:tt)*) => {
        #[cfg(all(target_os = "none", target_arch = "x86_64"))]
        $crate::kernel::log::log_structured(
            $crate::kernel::log::LogLevel::Info,
            $subsys,
            format_args!($($arg)*),
        );
    };
}

/// Emits a `WARN`-level kernel log line.
#[macro_export]
macro_rules! kwarn {
    ($subsys:expr, $($arg:tt)*) => {
        #[cfg(all(target_os = "none", target_arch = "x86_64"))]
        $crate::kernel::log::log_structured(
            $crate::kernel::log::LogLevel::Warn,
            $subsys,
            format_args!($($arg)*),
        );
    };
}

/// Emits an `ERROR`-level kernel log line.
#[macro_export]
macro_rules! kerror {
    ($subsys:expr, $($arg:tt)*) => {
        #[cfg(all(target_os = "none", target_arch = "x86_64"))]
        $crate::kernel::log::log_structured(
            $crate::kernel::log::LogLevel::Error,
            $subsys,
            format_args!($($arg)*),
        );
    };
}

/// Emits a `DEBUG`-level kernel log line.
#[macro_export]
macro_rules! kdebug {
    ($subsys:expr, $($arg:tt)*) => {
        #[cfg(all(target_os = "none", target_arch = "x86_64"))]
        $crate::kernel::log::log_structured(
            $crate::kernel::log::LogLevel::Debug,
            $subsys,
            format_args!($($arg)*),
        );
    };
}

/// Emits a machine-parseable `TRACE|...` record over COM1 serial.
#[macro_export]
macro_rules! ktrace {
    ($($arg:tt)*) => {
        #[cfg(all(target_os = "none", target_arch = "x86_64"))]
        $crate::kernel::log::log_trace(format_args!($($arg)*));
    };
}
