//! Host-side tests for PIT hardware divisor math and monotonic TickClock.

use utkarsh_micro_os::timer::{
    compute_divisor, PitError, TickClock, PIT_BASE_HZ, PIT_MAX_HZ, PIT_MIN_HZ,
};

#[test]
fn pit_divisor_calculation_is_accurate() {
    assert_eq!(compute_divisor(100), Ok((PIT_BASE_HZ / 100) as u16)); // 11931
    assert_eq!(compute_divisor(PIT_MIN_HZ), Ok((PIT_BASE_HZ / PIT_MIN_HZ) as u16));
    assert_eq!(compute_divisor(PIT_MAX_HZ), Ok((PIT_BASE_HZ / PIT_MAX_HZ) as u16));
}

#[test]
fn pit_divisor_rejects_invalid_frequencies() {
    assert_eq!(compute_divisor(0), Err(PitError::ZeroFrequency));
    assert!(matches!(
        compute_divisor(10),
        Err(PitError::OutOfRange { requested: 10, .. })
    ));
    assert!(matches!(
        compute_divisor(5000),
        Err(PitError::OutOfRange { requested: 5000, .. })
    ));
}

#[test]
fn tick_clock_advances_monotonically_and_converts_ms() {
    let clock = TickClock::new(100);
    assert_eq!(clock.now(), 0);
    assert_eq!(clock.advance(), 1);
    assert_eq!(clock.advance(), 2);
    assert_eq!(clock.advance(), 3);
    assert_eq!(clock.elapsed_since(1), 2);
    assert_eq!(clock.ticks_to_ms(25), 250);

    let stats = clock.stats();
    assert_eq!(stats.frequency_hz, 100);
    assert_eq!(stats.total_ticks, 3);
    assert_eq!(stats.uptime_ms, 30);

    clock.reset();
    assert_eq!(clock.now(), 0);
}
