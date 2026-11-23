//! Synchronization primitives for Utkarsh Micro-OS.
//!
//! Provides a test-and-set [`SpinLock`] with contention telemetry and an
//! interrupt-safe [`IrqSpinLock`] that prevents single-core IRQ deadlocks by
//! masking hardware interrupts across critical sections.

pub mod spinlock;

pub use spinlock::{IrqSpinLock, IrqSpinLockGuard, LockStats, SpinLock, SpinLockGuard};
