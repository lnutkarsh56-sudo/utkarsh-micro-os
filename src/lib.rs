//! Utkarsh Micro-OS — Educational x86_64 Bare-Metal Rust Micro-OS Library.
//!
//! Structured as a `#![no_std]` library so the exact same kernel mechanisms
//! (task state machine, FIFO ready queue, Round Robin & Dynamic Time Quantum
//! scheduler, bump allocator, spinlock, and PIT divisor math) compile both into
//! the bare-metal `x86_64-unknown-none` Limine kernel AND into the host-side
//! `cargo test` verification suite.

#![no_std]

pub mod drivers;
pub mod kernel;
pub mod memory;
pub mod scheduler;
pub mod sync;
pub mod task;
pub mod timer;
