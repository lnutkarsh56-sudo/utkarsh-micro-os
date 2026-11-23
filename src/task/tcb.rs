//! Task Control Block (TCB), Task IDs, validated state machine, and telemetry.

use core::fmt;

use crate::task::context::TaskContext;

/// Maximum length in bytes of a task's ASCII name stored inline in its TCB.
pub const MAX_TASK_NAME_LEN: usize = 24;

/// Unique kernel identifier for a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(pub u32);

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "T{}", self.0)
    }
}

/// Lifecycle states of a kernel task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    /// Task struct constructed, not yet admitted to the ready queue.
    New,
    /// Task is runnable and waiting in the ready queue.
    Ready,
    /// Task is currently executing on the CPU.
    Running,
    /// Task is waiting on an event or resource and cannot be dispatched.
    Blocked,
    /// Task has completed execution (terminal state).
    Terminated,
}

impl TaskState {
    /// Returns `true` if transitioning from `self` to `target` is valid.
    pub const fn can_transition_to(self, target: TaskState) -> bool {
        matches!(
            (self, target),
            (TaskState::New, TaskState::Ready)
                | (TaskState::Ready, TaskState::Running)
                | (TaskState::Ready, TaskState::Terminated)
                | (TaskState::Running, TaskState::Ready)
                | (TaskState::Running, TaskState::Blocked)
                | (TaskState::Running, TaskState::Terminated)
                | (TaskState::Blocked, TaskState::Ready)
                | (TaskState::Blocked, TaskState::Terminated)
        )
    }

    /// Short uppercase string label for structured kernel logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            TaskState::New => "NEW",
            TaskState::Ready => "READY",
            TaskState::Running => "RUNNING",
            TaskState::Blocked => "BLOCKED",
            TaskState::Terminated => "TERMINATED",
        }
    }
}

impl fmt::Display for TaskState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Descriptive workload label for tracing and experimental comparison.
/// Note: The dynamic quantum engine adapts from *observed* burst & yield metrics,
/// not by hardcoding this hint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkloadHint {
    Interactive,
    Balanced,
    CpuBound,
}

impl WorkloadHint {
    pub const fn as_str(self) -> &'static str {
        match self {
            WorkloadHint::Interactive => "INTERACTIVE",
            WorkloadHint::Balanced => "BALANCED",
            WorkloadHint::CpuBound => "CPU_BOUND",
        }
    }
}

/// Errors produced by task lifecycle operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskError {
    InvalidTransition { from: TaskState, to: TaskState },
    InvalidStack,
    EmptyName,
    TaskTableFull,
    TaskNotFound(TaskId),
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TaskError::InvalidTransition { from, to } => {
                write!(f, "invalid task state transition: {} -> {}", from, to)
            }
            TaskError::InvalidStack => write!(f, "invalid kernel task stack"),
            TaskError::EmptyName => write!(f, "task name must not be empty"),
            TaskError::TaskTableFull => write!(f, "kernel task table is full"),
            TaskError::TaskNotFound(id) => write!(f, "task {} not found", id),
        }
    }
}

/// Per-task runtime scheduling and performance telemetry.
///
/// Uses integer fixed-point arithmetic (`ewma_burst_x10`, scaled by 10) so the
/// x86_64 soft-float kernel never executes SSE/x87 floating-point instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TaskMetrics {
    pub arrival_tick: u64,
    pub first_run_tick: Option<u64>,
    pub completion_tick: Option<u64>,
    pub total_cpu_ticks: u64,
    pub total_wait_ticks: u64,
    pub context_switches_in: u64,
    pub preemptions: u64,
    pub voluntary_yields: u64,
    pub last_burst_ticks: u64,
    /// Exponentially weighted moving average of observed burst length, scaled ×10.
    pub ewma_burst_x10: u64,
    /// Number of consecutive time slices ended by preemption (reset on voluntary yield).
    pub preempt_streak: u32,
}

impl TaskMetrics {
    /// Creates initial metrics for a task arriving at `arrival_tick`.
    pub const fn new(arrival_tick: u64, initial_quantum: u64) -> Self {
        Self {
            arrival_tick,
            first_run_tick: None,
            completion_tick: None,
            total_cpu_ticks: 0,
            total_wait_ticks: 0,
            context_switches_in: 0,
            preemptions: 0,
            voluntary_yields: 0,
            last_burst_ticks: 0,
            ewma_burst_x10: initial_quantum * 10,
            preempt_streak: 0,
        }
    }

    /// Updates integer fixed-point EWMA (`alpha = 0.5`):
    /// `new_ewma = (old_ewma + observed_burst * 10) / 2`.
    pub fn record_burst(&mut self, burst_ticks: u64, preempted: bool) {
        let clamped = if burst_ticks == 0 { 1 } else { burst_ticks };
        self.last_burst_ticks = clamped;
        let sample_x10 = clamped.saturating_mul(10);
        if self.preemptions + self.voluntary_yields == 0 {
            self.ewma_burst_x10 = sample_x10;
        } else {
            self.ewma_burst_x10 = (self.ewma_burst_x10 + sample_x10) / 2;
        }

        if preempted {
            self.preemptions += 1;
            self.preempt_streak = self.preempt_streak.saturating_add(1);
        } else {
            self.voluntary_yields += 1;
            self.preempt_streak = 0;
        }
    }

    /// Response time in ticks (`first_run_tick - arrival_tick`).
    pub fn response_time(&self) -> Option<u64> {
        self.first_run_tick
            .map(|first| first.saturating_sub(self.arrival_tick))
    }

    /// Turnaround time in ticks (`completion_tick - arrival_tick`).
    pub fn turnaround_time(&self) -> Option<u64> {
        self.completion_tick
            .map(|done| done.saturating_sub(self.arrival_tick))
    }
}

/// Kernel Task Control Block (TCB).
#[derive(Clone, Copy)]
pub struct TaskControlBlock {
    pub id: TaskId,
    name_buf: [u8; MAX_TASK_NAME_LEN],
    name_len: usize,
    pub state: TaskState,
    pub context: TaskContext,
    pub stack_base: usize,
    pub stack_size: usize,
    pub entry: Option<fn(usize)>,
    pub arg: usize,
    pub current_quantum: u64,
    pub slice_ticks_used: u64,
    pub workload_hint: WorkloadHint,
    pub metrics: TaskMetrics,
}

impl TaskControlBlock {
    /// Constructs a new TCB in [`TaskState::New`].
    pub fn new(
        id: TaskId,
        name: &str,
        workload_hint: WorkloadHint,
        arrival_tick: u64,
        initial_quantum: u64,
        entry: Option<fn(usize)>,
        arg: usize,
    ) -> Result<Self, TaskError> {
        if name.is_empty() {
            return Err(TaskError::EmptyName);
        }
        let mut name_buf = [0u8; MAX_TASK_NAME_LEN];
        let bytes = name.as_bytes();
        let len = bytes.len().min(MAX_TASK_NAME_LEN);
        name_buf[..len].copy_from_slice(&bytes[..len]);

        Ok(Self {
            id,
            name_buf,
            name_len: len,
            state: TaskState::New,
            context: TaskContext::empty(),
            stack_base: 0,
            stack_size: 0,
            entry,
            arg,
            current_quantum: initial_quantum.max(1),
            slice_ticks_used: 0,
            workload_hint,
            metrics: TaskMetrics::new(arrival_tick, initial_quantum.max(1)),
        })
    }

    /// Returns the task's UTF-8 name slice.
    pub fn name(&self) -> &str {
        core::str::from_utf8(&self.name_buf[..self.name_len]).unwrap_or("unknown")
    }

    /// Transitions the task to `target` if the transition is permitted by the OS
    /// task lifecycle state machine.
    pub fn transition_to(&mut self, target: TaskState) -> Result<(), TaskError> {
        if self.state.can_transition_to(target) {
            self.state = target;
            Ok(())
        } else {
            Err(TaskError::InvalidTransition {
                from: self.state,
                to: target,
            })
        }
    }

    /// Attaches an allocated kernel stack and prepared [`TaskContext`] to this TCB.
    pub fn attach_stack(
        &mut self,
        stack_base: usize,
        stack_size: usize,
        context: TaskContext,
    ) -> Result<(), TaskError> {
        if stack_base == 0 || stack_size < 64 {
            return Err(TaskError::InvalidStack);
        }
        self.stack_base = stack_base;
        self.stack_size = stack_size;
        self.context = context;
        Ok(())
    }

    /// Returns remaining ticks in the current time quantum.
    pub fn remaining_quantum(&self) -> u64 {
        self.current_quantum.saturating_sub(self.slice_ticks_used)
    }
}
