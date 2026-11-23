//! Host-side concurrency and mutual-exclusion tests for SpinLock and IrqSpinLock.

use std::sync::Arc;
use std::thread;

use utkarsh_micro_os::sync::{IrqSpinLock, SpinLock};

#[test]
fn spinlock_try_lock_and_drop_semantics() {
    let lock = SpinLock::new(10u64);
    assert!(!lock.is_locked());

    let mut guard = lock.try_lock().expect("first try_lock must succeed");
    assert!(lock.is_locked());
    assert!(lock.try_lock().is_none(), "second try_lock while held must fail");
    *guard += 5;
    drop(guard);

    assert!(!lock.is_locked());
    assert_eq!(*lock.lock(), 15);
    assert_eq!(lock.stats().acquisitions, 2);
}

#[test]
fn spinlock_prevents_lost_updates_under_multithreaded_contention() {
    let shared = Arc::new(SpinLock::new(0u64));
    let threads = 4;
    let iters = 5_000;

    let mut handles = Vec::new();
    for _ in 0..threads {
        let s = Arc::clone(&shared);
        handles.push(thread::spawn(move || {
            for _ in 0..iters {
                let mut g = s.lock();
                *g += 1;
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }

    assert_eq!(*shared.lock(), (threads * iters) as u64);
    assert!(shared.stats().acquisitions >= (threads * iters) as u64);
}

#[test]
fn irq_spinlock_protects_shared_state_across_threads() {
    let shared = Arc::new(IrqSpinLock::new(0u64));
    let mut handles = Vec::new();
    for _ in 0..4 {
        let s = Arc::clone(&shared);
        handles.push(thread::spawn(move || {
            for _ in 0..2_500 {
                let mut g = s.lock();
                *g += 1;
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(*shared.lock(), 10_000);
}
