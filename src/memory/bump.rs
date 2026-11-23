//! Alignment-aware Bump Allocator for Utkarsh Micro-OS.
//!
//! # How a Bump Allocator works
//! A bump (linear) allocator maintains a single monotonically advancing pointer
//! `next` within a contiguous region `[heap_start, heap_end)`.
//!
//! - **Allocation (`O(1)`):** Align `next` upward to the requested alignment,
//!   verify `aligned + size <= heap_end`, advance `next`, and return `aligned`.
//! - **Deallocation (`O(1)`):** Decrements `active_allocations`. Individual
//!   interior blocks are not reused until *all* active allocations have been
//!   freed, at which point `next` resets to `heap_start` (arena reclamation).
//!
//! This design makes allocation latency strictly constant (`O(1)`), exposes
//! internal/reclamation trade-offs clearly for CA-6 analysis, and uses minimal
//! well-justified `unsafe` code.

use core::alloc::{GlobalAlloc, Layout};
use core::fmt;
use core::ptr;

use crate::sync::IrqSpinLock;

/// Errors returned by [`BumpAllocator`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllocError {
    /// Allocator has not been initialized with a valid memory region.
    NotInitialized,
    /// Allocation size was zero bytes.
    ZeroSize,
    /// Requested alignment was zero or not a power of two.
    InvalidAlignment,
    /// Not enough free space remained (or address arithmetic overflowed).
    OutOfMemory,
    /// Provided heap region was invalid (zero size or overflow).
    InvalidRegion,
}

impl fmt::Display for AllocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AllocError::NotInitialized => write!(f, "allocator not initialized"),
            AllocError::ZeroSize => write!(f, "cannot allocate zero bytes"),
            AllocError::InvalidAlignment => write!(f, "alignment must be a power of two"),
            AllocError::OutOfMemory => write!(f, "out of kernel heap memory"),
            AllocError::InvalidRegion => write!(f, "invalid heap memory region"),
        }
    }
}

/// Snapshot of kernel heap usage and allocation telemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemoryStats {
    pub heap_start: usize,
    pub heap_size: usize,
    pub bytes_used: usize,
    pub bytes_free: usize,
    pub peak_bytes_used: usize,
    pub active_allocations: usize,
    pub total_allocations: u64,
    pub total_deallocations: u64,
    pub failed_allocations: u64,
    pub arena_resets: u64,
}

/// Aligns `addr` upward to the next multiple of `align`.
///
/// Returns `None` if `align` is not a power of two or if rounding overflows `usize`.
#[inline]
pub const fn align_up(addr: usize, align: usize) -> Option<usize> {
    if align == 0 || (align & (align - 1)) != 0 {
        return None;
    }
    let mask = align - 1;
    match addr.checked_add(mask) {
        Some(v) => Some(v & !mask),
        None => None,
    }
}

/// Core bump allocator state (not internally synchronized; wrap in [`KernelAllocator`]).
#[derive(Debug)]
pub struct BumpAllocator {
    heap_start: usize,
    heap_end: usize,
    next: usize,
    active_allocations: usize,
    peak_bytes_used: usize,
    total_allocations: u64,
    total_deallocations: u64,
    failed_allocations: u64,
    arena_resets: u64,
    initialized: bool,
}

impl BumpAllocator {
    /// Creates an uninitialized bump allocator suitable for `static` storage.
    pub const fn new_uninit() -> Self {
        Self {
            heap_start: 0,
            heap_end: 0,
            next: 0,
            active_allocations: 0,
            peak_bytes_used: 0,
            total_allocations: 0,
            total_deallocations: 0,
            failed_allocations: 0,
            arena_resets: 0,
            initialized: false,
        }
    }

    /// Initializes the bump allocator over `[heap_start, heap_start + heap_size)`.
    ///
    /// # Safety
    /// Caller must guarantee that `[heap_start, heap_start + heap_size)` is a valid,
    /// writable, exclusively owned virtual memory range that remains valid for the
    /// lifetime of all allocations made from this allocator.
    pub unsafe fn init(&mut self, heap_start: usize, heap_size: usize) -> Result<(), AllocError> {
        if heap_start == 0 || heap_size == 0 {
            return Err(AllocError::InvalidRegion);
        }
        let heap_end = heap_start
            .checked_add(heap_size)
            .ok_or(AllocError::InvalidRegion)?;

        self.heap_start = heap_start;
        self.heap_end = heap_end;
        self.next = heap_start;
        self.active_allocations = 0;
        self.peak_bytes_used = 0;
        self.total_allocations = 0;
        self.total_deallocations = 0;
        self.failed_allocations = 0;
        self.arena_resets = 0;
        self.initialized = true;
        Ok(())
    }

    /// Allocates `size` bytes aligned to `align`.
    pub fn allocate(&mut self, size: usize, align: usize) -> Result<*mut u8, AllocError> {
        if !self.initialized {
            self.failed_allocations += 1;
            return Err(AllocError::NotInitialized);
        }
        if size == 0 {
            self.failed_allocations += 1;
            return Err(AllocError::ZeroSize);
        }
        if !align.is_power_of_two() {
            self.failed_allocations += 1;
            return Err(AllocError::InvalidAlignment);
        }

        let alloc_start = match align_up(self.next, align) {
            Some(a) => a,
            None => {
                self.failed_allocations += 1;
                return Err(AllocError::OutOfMemory);
            }
        };

        let alloc_end = match alloc_start.checked_add(size) {
            Some(e) => e,
            None => {
                self.failed_allocations += 1;
                return Err(AllocError::OutOfMemory);
            }
        };

        if alloc_end > self.heap_end {
            self.failed_allocations += 1;
            return Err(AllocError::OutOfMemory);
        }

        self.next = alloc_end;
        self.active_allocations += 1;
        self.total_allocations += 1;

        let used = self.next - self.heap_start;
        if used > self.peak_bytes_used {
            self.peak_bytes_used = used;
        }

        Ok(alloc_start as *mut u8)
    }

    /// Records deallocation of a previously allocated block.
    ///
    /// When `active_allocations` drops to zero, the bump pointer resets to
    /// `heap_start`, reclaiming 100% of the arena.
    pub fn deallocate(&mut self, ptr: *mut u8) -> bool {
        if !self.initialized || ptr.is_null() {
            return false;
        }
        let addr = ptr as usize;
        if addr < self.heap_start || addr >= self.heap_end {
            return false;
        }
        if self.active_allocations == 0 {
            return false;
        }

        self.active_allocations -= 1;
        self.total_deallocations += 1;

        if self.active_allocations == 0 {
            self.next = self.heap_start;
            self.arena_resets += 1;
        }
        true
    }

    /// Explicitly resets the bump arena to empty.
    ///
    /// # Safety
    /// Caller must ensure no live references or active task stacks still point
    /// inside this heap region.
    pub unsafe fn force_reset(&mut self) {
        if self.initialized {
            self.next = self.heap_start;
            self.active_allocations = 0;
            self.arena_resets += 1;
        }
    }

    /// Returns a snapshot of allocator metrics.
    pub fn stats(&self) -> MemoryStats {
        let heap_size = self.heap_end.saturating_sub(self.heap_start);
        let bytes_used = self.next.saturating_sub(self.heap_start);
        let bytes_free = self.heap_end.saturating_sub(self.next);
        MemoryStats {
            heap_start: self.heap_start,
            heap_size,
            bytes_used,
            bytes_free,
            peak_bytes_used: self.peak_bytes_used,
            active_allocations: self.active_allocations,
            total_allocations: self.total_allocations,
            total_deallocations: self.total_deallocations,
            failed_allocations: self.failed_allocations,
            arena_resets: self.arena_resets,
        }
    }
}

/// Interrupt-safe kernel bump allocator wrapper implementing [`GlobalAlloc`].
pub struct KernelAllocator {
    inner: IrqSpinLock<BumpAllocator>,
}

impl KernelAllocator {
    /// Creates an uninitialized `KernelAllocator`.
    pub const fn new() -> Self {
        Self {
            inner: IrqSpinLock::new(BumpAllocator::new_uninit()),
        }
    }

    /// Initializes the underlying bump allocator region.
    ///
    /// # Safety
    /// Same safety requirements as [`BumpAllocator::init`].
    pub unsafe fn init(&self, heap_start: usize, heap_size: usize) -> Result<(), AllocError> {
        self.inner.lock().init(heap_start, heap_size)
    }

    /// Allocates `size` bytes with `align`-byte alignment.
    pub fn alloc_checked(&self, size: usize, align: usize) -> Result<*mut u8, AllocError> {
        self.inner.lock().allocate(size, align)
    }

    /// Allocates a 16-byte-aligned kernel stack of `size` bytes and zeroes it.
    pub fn alloc_stack(&self, size: usize) -> Result<usize, AllocError> {
        let ptr = self.inner.lock().allocate(size, 16)?;
        // SAFETY: `allocate` guarantees `ptr` is valid, writable, 16-byte aligned,
        // and spans `size` bytes inside our exclusively owned kernel heap.
        unsafe {
            ptr::write_bytes(ptr, 0, size);
        }
        Ok(ptr as usize)
    }

    /// Deallocates a previously allocated pointer.
    pub fn dealloc_checked(&self, ptr: *mut u8) -> bool {
        self.inner.lock().deallocate(ptr)
    }

    /// Explicitly resets the arena between isolated kernel test phases.
    ///
    /// # Safety
    /// Caller must ensure no live references or active task stacks remain in the heap.
    pub unsafe fn force_reset(&self) {
        self.inner.lock().force_reset();
    }

    /// Returns a snapshot of allocator metrics.
    pub fn stats(&self) -> MemoryStats {
        self.inner.lock().stats()
    }
}

impl Default for KernelAllocator {
    fn default() -> Self {
        Self::new()
    }
}

// SAFETY: `KernelAllocator` synchronizes access via `IrqSpinLock` and delegates
// alignment/bounds validation to `BumpAllocator`.
unsafe impl GlobalAlloc for KernelAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        match self.inner.lock().allocate(layout.size(), layout.align()) {
            Ok(ptr) => ptr,
            Err(_) => ptr::null_mut(),
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        let _ = self.inner.lock().deallocate(ptr);
    }
}

/// Global kernel bump allocator instance used by the bare-metal kernel.
pub static KERNEL_ALLOCATOR: KernelAllocator = KernelAllocator::new();
