//! Monotonic kernel tick clock and timer diagnostics.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Snapshot of timer tick activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TimerStats {
    pub frequency_hz: u32,
    pub total_ticks: u64,
    pub uptime_ms: u64,
}

/// Lock-free monotonic tick counter incremented on every hardware timer IRQ.
pub struct TickClock {
    ticks: AtomicU64,
    frequency_hz: AtomicU32,
}

impl TickClock {
    /// Creates a new `TickClock` with the specified initial frequency in Hz.
    pub const fn new(default_hz: u32) -> Self {
        Self {
            ticks: AtomicU64::new(0),
            frequency_hz: AtomicU32::new(default_hz),
        }
    }

    /// Sets the configured timer interrupt frequency in Hz.
    pub fn set_frequency_hz(&self, hz: u32) {
        self.frequency_hz.store(hz.max(1), Ordering::Relaxed);
    }

    /// Returns the configured timer frequency in Hz.
    pub fn frequency_hz(&self) -> u32 {
        self.frequency_hz.load(Ordering::Relaxed)
    }

    /// Increments the monotonic tick counter by 1 and returns the new tick value.
    #[inline]
    pub fn advance(&self) -> u64 {
        self.ticks.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Reads the current tick count.
    #[inline]
    pub fn now(&self) -> u64 {
        self.ticks.load(Ordering::SeqCst)
    }

    /// Resets the tick count to zero (for isolated tests).
    pub fn reset(&self) {
        self.ticks.store(0, Ordering::SeqCst);
    }

    /// Computes elapsed ticks since `start_tick` (saturating at 0).
    pub fn elapsed_since(&self, start_tick: u64) -> u64 {
        self.now().saturating_sub(start_tick)
    }

    /// Converts a tick count to whole milliseconds using integer arithmetic.
    pub fn ticks_to_ms(&self, ticks: u64) -> u64 {
        let hz = self.frequency_hz().max(1) as u64;
        ticks.saturating_mul(1000) / hz
    }

    /// Returns a snapshot of timer statistics.
    pub fn stats(&self) -> TimerStats {
        let total_ticks = self.now();
        TimerStats {
            frequency_hz: self.frequency_hz(),
            total_ticks,
            uptime_ms: self.ticks_to_ms(total_ticks),
        }
    }
}

/// Global system tick clock driven by hardware PIT IRQ0.
pub static SYSTEM_CLOCK: TickClock = TickClock::new(100);
