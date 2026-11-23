//! Task representation, execution context, and lifecycle state machine.

pub mod context;
pub mod tcb;

pub use context::TaskContext;
pub use tcb::{
    TaskControlBlock, TaskError, TaskId, TaskMetrics, TaskState, WorkloadHint, MAX_TASK_NAME_LEN,
};
