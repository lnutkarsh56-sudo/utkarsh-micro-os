//! Kernel memory management for Utkarsh Micro-OS.
//!
//! Implements a deterministic, alignment-aware [`BumpAllocator`] wrapped in an
//! interrupt-safe [`KernelAllocator`] with telemetry and full boundary/OOM checks.

pub mod bump;

pub use bump::{align_up, AllocError, BumpAllocator, KernelAllocator, MemoryStats, KERNEL_ALLOCATOR};
