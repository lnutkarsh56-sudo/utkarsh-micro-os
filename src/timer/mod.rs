//! Hardware timer (Intel 8253/8254 PIT) and monotonic kernel tick clock.

pub mod clock;
pub mod pit;

pub use clock::{TickClock, TimerStats};
pub use pit::{compute_divisor, PitError, PIT_BASE_HZ, PIT_MAX_HZ, PIT_MIN_HZ};
