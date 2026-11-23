//! CPU scheduling subsystem for Utkarsh Micro-OS.
//!
//! Implements a circular FIFO [`ReadyQueue`], a baseline static Round Robin
//! policy, and the CA-6 specialization: Load- & Behavior-Adaptive
//! [`DynamicQuantumConfig`] Round Robin scheduling.

pub mod dynamic_quantum;
pub mod engine;
pub mod ready_queue;

pub use dynamic_quantum::{
    compute_dynamic_quantum, DynamicQuantumConfig, QuantumDecision, QuantumReason,
};
pub use engine::{
    DispatchInfo, Scheduler, SchedulerError, SchedulerSummary, SchedulingPolicy, SwitchPlan,
    TickOutcome,
};
pub use ready_queue::{QueueError, ReadyQueue};
