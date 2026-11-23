//! Spinlock and interrupt-safe spinlock implementations with contention telemetry.
//!
//! # Why interrupt-safe locking matters in a single-core kernel
//! If a kernel task acquires `SpinLock` protecting the scheduler or console and
//! a hardware PIT timer interrupt (IRQ0) fires before the lock is released, the
//! interrupt handler would spin forever waiting for a lock held by the interrupted
//! task — causing a permanent single-core deadlock.
//!
//! [`IrqSpinLock`] solves this by saving the CPU's interrupt-enable flag (`IF` in
//! `RFLAGS`), executing `cli` to disable maskable interrupts, acquiring the lock,
//! and restoring the previous interrupt state on drop.

use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Observable contention and acquisition statistics for a lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LockStats {
    /// Total successful lock acquisitions.
    pub acquisitions: u64,
    /// Number of acquisitions that had to spin at least once.
    pub contended_acquisitions: u64,
    /// Cumulative spin-loop iterations spent waiting for the lock.
    pub total_spins: u64,
}

/// Basic atomic test-and-set spinlock with contention telemetry.
pub struct SpinLock<T> {
    locked: AtomicBool,
    acquisitions: AtomicU64,
    contended_acquisitions: AtomicU64,
    total_spins: AtomicU64,
    data: UnsafeCell<T>,
}

// SAFETY: `SpinLock<T>` enforces exclusive access to the inner `T` through an
// atomic lock with Acquire/Release memory ordering, so sharing `&SpinLock<T>`
// across execution contexts is safe whenever `T: Send`.
unsafe impl<T: Send> Sync for SpinLock<T> {}
// SAFETY: Moving `SpinLock<T>` to another context is safe whenever `T: Send`.
unsafe impl<T: Send> Send for SpinLock<T> {}

impl<T> SpinLock<T> {
    /// Creates a new unlocked `SpinLock` wrapping `value`.
    pub const fn new(value: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            acquisitions: AtomicU64::new(0),
            contended_acquisitions: AtomicU64::new(0),
            total_spins: AtomicU64::new(0),
            data: UnsafeCell::new(value),
        }
    }

    /// Attempts to acquire the lock without spinning.
    /// Returns `Some(guard)` on success or `None` if already locked.
    pub fn try_lock(&self) -> Option<SpinLockGuard<'_, T>> {
        if self
            .locked
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            self.acquisitions.fetch_add(1, Ordering::Relaxed);
            Some(SpinLockGuard { lock: self })
        } else {
            None
        }
    }

    /// Spins until the lock is acquired, recording contention statistics.
    pub fn lock(&self) -> SpinLockGuard<'_, T> {
        let mut spins: u64 = 0;
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            spins += 1;
            // Test-and-test-and-set reduces cache-line bouncing while spinning.
            while self.locked.load(Ordering::Relaxed) {
                core::hint::spin_loop();
            }
        }

        self.acquisitions.fetch_add(1, Ordering::Relaxed);
        if spins > 0 {
            self.contended_acquisitions.fetch_add(1, Ordering::Relaxed);
            self.total_spins.fetch_add(spins, Ordering::Relaxed);
        }

        SpinLockGuard { lock: self }
    }

    /// Returns `true` if the lock is currently held.
    pub fn is_locked(&self) -> bool {
        self.locked.load(Ordering::Relaxed)
    }

    /// Returns a snapshot of lock contention statistics.
    pub fn stats(&self) -> LockStats {
        LockStats {
            acquisitions: self.acquisitions.load(Ordering::Relaxed),
            contended_acquisitions: self.contended_acquisitions.load(Ordering::Relaxed),
            total_spins: self.total_spins.load(Ordering::Relaxed),
        }
    }

    /// Resets telemetry counters (useful between independent test cases).
    pub fn reset_stats(&self) {
        self.acquisitions.store(0, Ordering::Relaxed);
        self.contended_acquisitions.store(0, Ordering::Relaxed);
        self.total_spins.store(0, Ordering::Relaxed);
    }

    /// Forces the lock to unlocked state.
    ///
    /// # Safety
    /// Caller must guarantee no `SpinLockGuard` currently exists and no other
    /// execution context is inside the critical section.
    pub unsafe fn force_unlock(&self) {
        self.locked.store(false, Ordering::Release);
    }
}

/// RAII guard for [`SpinLock`]. Automatically releases the lock on drop.
pub struct SpinLockGuard<'a, T> {
    lock: &'a SpinLock<T>,
}

impl<T> Deref for SpinLockGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        // SAFETY: Holding `SpinLockGuard` guarantees exclusive access to `data`.
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for SpinLockGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: Holding `SpinLockGuard` guarantees exclusive mutable access to `data`.
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for SpinLockGuard<'_, T> {
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
    }
}

/// Interrupt-safe spinlock: disables maskable hardware interrupts while held
/// and restores the prior interrupt-enable state when dropped.
pub struct IrqSpinLock<T> {
    inner: SpinLock<T>,
}

// SAFETY: Delegates synchronization invariants to `SpinLock<T>`.
unsafe impl<T: Send> Sync for IrqSpinLock<T> {}
// SAFETY: Delegates ownership transfer invariants to `SpinLock<T>`.
unsafe impl<T: Send> Send for IrqSpinLock<T> {}

impl<T> IrqSpinLock<T> {
    /// Creates a new unlocked `IrqSpinLock`.
    pub const fn new(value: T) -> Self {
        Self {
            inner: SpinLock::new(value),
        }
    }

    /// Disables hardware interrupts (on bare-metal x86_64), saves prior IF state,
    /// and acquires the underlying spinlock.
    pub fn lock(&self) -> IrqSpinLockGuard<'_, T> {
        let irq_was_enabled = save_and_disable_irq();
        let guard = self.inner.lock();
        IrqSpinLockGuard {
            guard: Some(guard),
            irq_was_enabled,
        }
    }

    /// Non-blocking attempt to acquire the interrupt-safe lock.
    pub fn try_lock(&self) -> Option<IrqSpinLockGuard<'_, T>> {
        let irq_was_enabled = save_and_disable_irq();
        match self.inner.try_lock() {
            Some(guard) => Some(IrqSpinLockGuard {
                guard: Some(guard),
                irq_was_enabled,
            }),
            None => {
                restore_irq(irq_was_enabled);
                None
            }
        }
    }

    /// Returns whether the lock is currently held.
    pub fn is_locked(&self) -> bool {
        self.inner.is_locked()
    }

    /// Returns lock contention statistics.
    pub fn stats(&self) -> LockStats {
        self.inner.stats()
    }

    /// Resets lock contention counters.
    pub fn reset_stats(&self) {
        self.inner.reset_stats();
    }
}

/// RAII guard for [`IrqSpinLock`]. Releases the lock FIRST, then restores
/// hardware interrupts if they were enabled prior to acquisition.
pub struct IrqSpinLockGuard<'a, T> {
    guard: Option<SpinLockGuard<'a, T>>,
    irq_was_enabled: bool,
}

impl<T> Deref for IrqSpinLockGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.guard.as_ref().expect("guard present before drop")
    }
}

impl<T> DerefMut for IrqSpinLockGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.guard.as_mut().expect("guard present before drop")
    }
}

impl<T> Drop for IrqSpinLockGuard<'_, T> {
    fn drop(&mut self) {
        // Release the spinlock BEFORE re-enabling interrupts to avoid any window
        // where an ISR fires while the lock is still held.
        self.guard.take();
        restore_irq(self.irq_was_enabled);
    }
}

#[inline]
fn save_and_disable_irq() -> bool {
    #[cfg(all(target_os = "none", target_arch = "x86_64"))]
    {
        let rflags: u64;
        // SAFETY: Reading RFLAGS via `pushfq; pop` and clearing IF via `cli` are
        // privileged Ring-0 instructions valid in our bare-metal kernel.
        // Note: `pushfq`/`pop` touches the stack and `cli` modifies RFLAGS, so
        // neither `nomem` nor `preserves_flags` may be specified here.
        unsafe {
            core::arch::asm!(
                "pushfq",
                "pop {0}",
                "cli",
                out(reg) rflags,
            );
        }
        (rflags & (1 << 9)) != 0
    }
    #[cfg(not(all(target_os = "none", target_arch = "x86_64")))]
    {
        // Host unit-test environment runs in userspace without Ring-0 `cli`.
        false
    }
}

#[inline]
fn restore_irq(was_enabled: bool) {
    #[cfg(all(target_os = "none", target_arch = "x86_64"))]
    {
        if was_enabled {
            // SAFETY: Restoring IF (`sti`) is valid in Ring-0 kernel mode once
            // the critical section lock has been released.
            unsafe {
                core::arch::asm!("sti", options(nomem, nostack));
            }
        }
    }
    #[cfg(not(all(target_os = "none", target_arch = "x86_64")))]
    {
        let _ = was_enabled;
    }
}
