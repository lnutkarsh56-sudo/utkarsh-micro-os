//! Core Round Robin & Dynamic Time Quantum Scheduler Engine.
//!
//! Platform-independent scheduling logic shared verbatim between the bare-metal
//! x86_64 kernel runtime (driven by hardware PIT IRQ0) and the host unit test suite.

use core::fmt;

use crate::scheduler::dynamic_quantum::{
    compute_dynamic_quantum, DynamicQuantumConfig, QuantumDecision, QuantumReason,
};
use crate::scheduler::ready_queue::{QueueError, ReadyQueue};
use crate::task::{TaskContext, TaskControlBlock, TaskError, TaskId, TaskState, WorkloadHint};

/// Scheduling policy selector (allows apples-to-apples comparison on identical workloads).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulingPolicy {
    /// Classical fixed-quantum Round Robin.
    StaticRoundRobin { quantum: u64 },
    /// Load- and behavior-adaptive Dynamic Quantum Round Robin (CA-6 specialization).
    DynamicRoundRobin(DynamicQuantumConfig),
}

impl SchedulingPolicy {
    /// Validates policy parameters.
    pub const fn validate(&self) -> Result<(), SchedulerError> {
        match self {
            SchedulingPolicy::StaticRoundRobin { quantum } => {
                if *quantum == 0 {
                    Err(SchedulerError::InvalidQuantumConfig)
                } else {
                    Ok(())
                }
            }
            SchedulingPolicy::DynamicRoundRobin(cfg) => cfg.validate(),
        }
    }

    /// Initial nominal quantum used when registering a new task.
    pub const fn base_quantum(&self) -> u64 {
        match self {
            SchedulingPolicy::StaticRoundRobin { quantum } => *quantum,
            SchedulingPolicy::DynamicRoundRobin(cfg) => cfg.base_quantum,
        }
    }

    /// Human-readable policy name for logs and traces.
    pub const fn name(&self) -> &'static str {
        match self {
            SchedulingPolicy::StaticRoundRobin { .. } => "STATIC_RR",
            SchedulingPolicy::DynamicRoundRobin(_) => "DYNAMIC_RR",
        }
    }
}

/// Errors produced by scheduler operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulerError {
    InvalidQuantumConfig,
    Task(TaskError),
    Queue(QueueError),
    NoRunningTask,
    TaskNotRunnable(TaskId),
}

impl From<TaskError> for SchedulerError {
    fn from(e: TaskError) -> Self {
        SchedulerError::Task(e)
    }
}

impl From<QueueError> for SchedulerError {
    fn from(e: QueueError) -> Self {
        SchedulerError::Queue(e)
    }
}

impl fmt::Display for SchedulerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SchedulerError::InvalidQuantumConfig => write!(f, "invalid quantum configuration"),
            SchedulerError::Task(e) => write!(f, "task error: {}", e),
            SchedulerError::Queue(e) => write!(f, "queue error: {}", e),
            SchedulerError::NoRunningTask => write!(f, "no task is currently running"),
            SchedulerError::TaskNotRunnable(id) => write!(f, "task {} is not runnable", id),
        }
    }
}

/// Information describing a dispatch event for tracing and context switching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispatchInfo {
    pub task_id: TaskId,
    pub decision: QuantumDecision,
    pub tick: u64,
}

/// Context-switch pointers returned by the scheduler so the caller can release
/// the scheduler spinlock BEFORE invoking low-level `switch_context`.
#[derive(Debug, Clone, Copy)]
pub struct SwitchPlan {
    pub from_id: Option<TaskId>,
    pub to_id: Option<TaskId>,
    pub old_ctx: *mut TaskContext,
    pub new_ctx: *const TaskContext,
    pub decision: Option<QuantumDecision>,
}

/// Result of processing a single hardware timer tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickOutcome {
    /// No task was running (CPU idle).
    Idle,
    /// Current task continues executing within its remaining quantum.
    Continue {
        running: TaskId,
        slice_used: u64,
        quantum: u64,
    },
    /// Current task's quantum expired; preempted and switched to `next`.
    Preempted {
        from: TaskId,
        to: TaskId,
        decision: QuantumDecision,
    },
}

/// Aggregate scheduler evaluation metrics (integer fixed-point for `no_std`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SchedulerSummary {
    pub total_ticks: u64,
    pub active_ticks: u64,
    pub idle_ticks: u64,
    pub total_tasks: usize,
    pub completed_tasks: usize,
    pub context_switches: u64,
    pub preemptions: u64,
    pub voluntary_yields: u64,
    pub quantum_adjustments: u64,
    /// Average waiting time across completed tasks, scaled ×10.
    pub avg_wait_x10: u64,
    /// Average turnaround time across completed tasks, scaled ×10.
    pub avg_turnaround_x10: u64,
    /// Average response time across tasks that ran, scaled ×10.
    pub avg_response_x10: u64,
    /// Jain's fairness index on CPU ticks across tasks, scaled ×1000 (1000 = 1.000).
    pub jains_fairness_x1000: u64,
}

/// Fixed-capacity kernel scheduler owning the TCB table and FIFO ready queue.
pub struct Scheduler<const MAX_TASKS: usize> {
    tasks: [Option<TaskControlBlock>; MAX_TASKS],
    ready_queue: ReadyQueue<MAX_TASKS>,
    current: Option<TaskId>,
    next_task_id: u32,
    policy: SchedulingPolicy,
    ticks: u64,
    active_ticks: u64,
    idle_ticks: u64,
    context_switches: u64,
    preemptions: u64,
    voluntary_yields: u64,
    quantum_adjustments: u64,
}

impl<const MAX_TASKS: usize> Scheduler<MAX_TASKS> {
    /// Creates a new scheduler initialized with `policy`.
    pub fn new(policy: SchedulingPolicy) -> Result<Self, SchedulerError> {
        policy.validate()?;
        Ok(Self {
            tasks: [None; MAX_TASKS],
            ready_queue: ReadyQueue::new(),
            current: None,
            next_task_id: 1,
            policy,
            ticks: 0,
            active_ticks: 0,
            idle_ticks: 0,
            context_switches: 0,
            preemptions: 0,
            voluntary_yields: 0,
            quantum_adjustments: 0,
        })
    }

    /// Const constructor with default Dynamic Round Robin policy for `static` storage.
    pub const fn new_const_default() -> Self {
        Self {
            tasks: [None; MAX_TASKS],
            ready_queue: ReadyQueue::new(),
            current: None,
            next_task_id: 1,
            policy: SchedulingPolicy::DynamicRoundRobin(DynamicQuantumConfig {
                min_quantum: 2,
                base_quantum: 4,
                max_quantum: 10,
                high_load_threshold: 4,
                low_load_threshold: 2,
            }),
            ticks: 0,
            active_ticks: 0,
            idle_ticks: 0,
            context_switches: 0,
            preemptions: 0,
            voluntary_yields: 0,
            quantum_adjustments: 0,
        }
    }

    /// Resets the scheduler completely with a new [`SchedulingPolicy`].
    pub fn reset(&mut self, policy: SchedulingPolicy) -> Result<(), SchedulerError> {
        policy.validate()?;
        for slot in &mut self.tasks {
            *slot = None;
        }
        self.ready_queue.clear();
        self.current = None;
        self.next_task_id = 1;
        self.policy = policy;
        self.ticks = 0;
        self.active_ticks = 0;
        self.idle_ticks = 0;
        self.context_switches = 0;
        self.preemptions = 0;
        self.voluntary_yields = 0;
        self.quantum_adjustments = 0;
        Ok(())
    }

    /// Returns the active scheduling policy.
    pub const fn policy(&self) -> SchedulingPolicy {
        self.policy
    }

    /// Returns the currently executing task ID, if any.
    pub const fn current_task_id(&self) -> Option<TaskId> {
        self.current
    }

    /// Returns current scheduler tick count.
    pub const fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Returns a reference to the FIFO ready queue.
    pub const fn ready_queue(&self) -> &ReadyQueue<MAX_TASKS> {
        &self.ready_queue
    }

    /// Looks up an immutable TCB reference by [`TaskId`].
    pub fn get_task(&self, id: TaskId) -> Option<&TaskControlBlock> {
        self.tasks
            .iter()
            .flatten()
            .find(|t| t.id == id)
    }

    /// Looks up a mutable TCB reference by [`TaskId`].
    pub fn get_task_mut(&mut self, id: TaskId) -> Option<&mut TaskControlBlock> {
        self.tasks
            .iter_mut()
            .flatten()
            .find(|t| t.id == id)
    }

    /// Returns a raw mutable pointer to a task's [`TaskContext`].
    pub fn task_context_ptr(&mut self, id: TaskId) -> Option<*mut TaskContext> {
        self.get_task_mut(id)
            .map(|tcb| &mut tcb.context as *mut TaskContext)
    }

    /// Iterates over all existing tasks in table order.
    pub fn iter_tasks(&self) -> impl Iterator<Item = &TaskControlBlock> {
        self.tasks.iter().flatten()
    }

    /// Returns number of tasks registered in the task table.
    pub fn task_count(&self) -> usize {
        self.tasks.iter().filter(|slot| slot.is_some()).count()
    }

    /// Returns `true` if every registered task has reached [`TaskState::Terminated`].
    pub fn all_tasks_terminated(&self) -> bool {
        let mut seen = false;
        for tcb in self.iter_tasks() {
            seen = true;
            if tcb.state != TaskState::Terminated {
                return false;
            }
        }
        seen
    }

    /// Creates a new task, transitions it `New -> Ready`, and enqueues it into
    /// the FIFO ready queue.
    pub fn spawn_task(
        &mut self,
        name: &str,
        workload_hint: WorkloadHint,
        entry: Option<fn(usize)>,
        arg: usize,
    ) -> Result<TaskId, SchedulerError> {
        let free_idx = self
            .tasks
            .iter()
            .position(|slot| slot.is_none())
            .ok_or(SchedulerError::Task(TaskError::TaskTableFull))?;

        let id = TaskId(self.next_task_id);
        let mut tcb = TaskControlBlock::new(
            id,
            name,
            workload_hint,
            self.ticks,
            self.policy.base_quantum(),
            entry,
            arg,
        )?;
        tcb.transition_to(TaskState::Ready)?;
        self.ready_queue.enqueue(id)?;

        self.tasks[free_idx] = Some(tcb);
        self.next_task_id = self.next_task_id.saturating_add(1);
        Ok(id)
    }

    /// Computes the quantum decision for `tcb` given the current ready queue length.
    fn compute_quantum_for(&self, tcb: &TaskControlBlock) -> QuantumDecision {
        match self.policy {
            SchedulingPolicy::StaticRoundRobin { quantum } => QuantumDecision {
                quantum,
                reason: QuantumReason::StaticBaseline,
                runnable_count: self.ready_queue.len() + 1,
                ewma_burst_x10: tcb.metrics.ewma_burst_x10,
                preempt_streak: tcb.metrics.preempt_streak,
            },
            SchedulingPolicy::DynamicRoundRobin(ref cfg) => {
                compute_dynamic_quantum(cfg, self.ready_queue.len(), &tcb.metrics)
            }
        }
    }

    /// Dequeues the next `Ready` task, computes its time quantum, transitions it
    /// `Ready -> Running`, and makes it the current task.
    pub fn dispatch_next(&mut self) -> Option<DispatchInfo> {
        let next_id = self.ready_queue.dequeue().ok()?;
        let decision = {
            let tcb = self.get_task(next_id)?;
            self.compute_quantum_for(tcb)
        };

        let now = self.ticks;
        let quantum_changed = {
            let tcb = self.get_task_mut(next_id)?;
            if tcb.transition_to(TaskState::Running).is_err() {
                return None;
            }
            let changed = tcb.current_quantum != decision.quantum;
            tcb.current_quantum = decision.quantum;
            tcb.slice_ticks_used = 0;
            if tcb.metrics.first_run_tick.is_none() {
                tcb.metrics.first_run_tick = Some(now);
            }
            tcb.metrics.context_switches_in += 1;
            changed
        };
        if quantum_changed {
            self.quantum_adjustments += 1;
        }

        self.current = Some(next_id);
        self.context_switches += 1;

        Some(DispatchInfo {
            task_id: next_id,
            decision,
            tick: now,
        })
    }

    /// Advances the scheduler by one timer tick.
    ///
    /// - Increments global tick counter.
    /// - Increments `total_wait_ticks` for every task waiting in `Ready` state.
    /// - Increments `total_cpu_ticks` and `slice_ticks_used` for the running task.
    /// - If `slice_ticks_used >= current_quantum`, preempts the running task,
    ///   updates its EWMA burst and preemption streak, moves it to the tail of
    ///   the ready queue, and dispatches the next ready task.
    pub fn on_timer_tick(&mut self) -> TickOutcome {
        self.ticks = self.ticks.saturating_add(1);

        // Charge waiting time to every Ready task currently waiting in the queue.
        for slot in &mut self.tasks {
            if let Some(tcb) = slot.as_mut() {
                if tcb.state == TaskState::Ready {
                    tcb.metrics.total_wait_ticks = tcb.metrics.total_wait_ticks.saturating_add(1);
                }
            }
        }

        let Some(curr_id) = self.current else {
            self.idle_ticks = self.idle_ticks.saturating_add(1);
            return TickOutcome::Idle;
        };

        self.active_ticks = self.active_ticks.saturating_add(1);

        let (slice_used, quantum) = {
            let Some(tcb) = self.get_task_mut(curr_id) else {
                self.current = None;
                return TickOutcome::Idle;
            };
            tcb.slice_ticks_used = tcb.slice_ticks_used.saturating_add(1);
            tcb.metrics.total_cpu_ticks = tcb.metrics.total_cpu_ticks.saturating_add(1);
            (tcb.slice_ticks_used, tcb.current_quantum)
        };

        if slice_used < quantum {
            return TickOutcome::Continue {
                running: curr_id,
                slice_used,
                quantum,
            };
        }

        // Time quantum expired -> preempt current task.
        if let Some(tcb) = self.get_task_mut(curr_id) {
            tcb.metrics.record_burst(slice_used, true);
            let _ = tcb.transition_to(TaskState::Ready);
        }
        self.preemptions = self.preemptions.saturating_add(1);
        self.current = None;
        let _ = self.ready_queue.enqueue(curr_id);

        if let Some(dispatch) = self.dispatch_next() {
            TickOutcome::Preempted {
                from: curr_id,
                to: dispatch.task_id,
                decision: dispatch.decision,
            }
        } else {
            TickOutcome::Idle
        }
    }

    /// Cooperatively yields the CPU from the running task before its quantum expires.
    ///
    /// Records the short burst (resetting `preempt_streak` to 0 so the Dynamic
    /// Quantum engine recognizes interactive behavior), re-enqueues the task at
    /// the back of the FIFO ready queue, and dispatches the next ready task.
    pub fn yield_current(&mut self) -> Result<(TaskId, DispatchInfo), SchedulerError> {
        let curr_id = self.current.ok_or(SchedulerError::NoRunningTask)?;
        if let Some(tcb) = self.get_task_mut(curr_id) {
            tcb.metrics.record_burst(tcb.slice_ticks_used, false);
            tcb.transition_to(TaskState::Ready)?;
        }
        self.voluntary_yields = self.voluntary_yields.saturating_add(1);
        self.current = None;
        self.ready_queue.enqueue(curr_id)?;

        let dispatch = self.dispatch_next().ok_or(SchedulerError::NoRunningTask)?;
        Ok((curr_id, dispatch))
    }

    /// Blocks the currently running task (`Running -> Blocked`) and dispatches
    /// the next ready task if one exists.
    pub fn block_current(&mut self) -> Result<(TaskId, Option<DispatchInfo>), SchedulerError> {
        let curr_id = self.current.ok_or(SchedulerError::NoRunningTask)?;
        if let Some(tcb) = self.get_task_mut(curr_id) {
            tcb.metrics.record_burst(tcb.slice_ticks_used, false);
            tcb.transition_to(TaskState::Blocked)?;
        }
        self.current = None;
        let next = self.dispatch_next();
        Ok((curr_id, next))
    }

    /// Unblocks a `Blocked` task (`Blocked -> Ready`) and appends it to the ready queue.
    pub fn unblock_task(&mut self, id: TaskId) -> Result<(), SchedulerError> {
        let tcb = self
            .get_task_mut(id)
            .ok_or(SchedulerError::Task(TaskError::TaskNotFound(id)))?;
        tcb.transition_to(TaskState::Ready)?;
        self.ready_queue.enqueue(id)?;
        Ok(())
    }

    /// Terminates the currently running task (`Running -> Terminated`), records
    /// its completion tick, and dispatches the next ready task if any remains.
    pub fn terminate_current(&mut self) -> Result<(TaskId, Option<DispatchInfo>), SchedulerError> {
        let curr_id = self.current.ok_or(SchedulerError::NoRunningTask)?;
        let now = self.ticks;
        if let Some(tcb) = self.get_task_mut(curr_id) {
            if tcb.slice_ticks_used > 0 {
                tcb.metrics.record_burst(tcb.slice_ticks_used, false);
            }
            tcb.transition_to(TaskState::Terminated)?;
            tcb.metrics.completion_tick = Some(now);
        }
        self.current = None;
        let next = self.dispatch_next();
        Ok((curr_id, next))
    }

    /// Computes aggregate performance & fairness metrics across all tasks.
    pub fn summary(&self) -> SchedulerSummary {
        let mut total_tasks: usize = 0;
        let mut completed_tasks: usize = 0;
        let mut sum_wait: u64 = 0;
        let mut sum_turnaround: u64 = 0;
        let mut sum_response: u64 = 0;
        let mut responded_tasks: u64 = 0;
        let mut sum_cpu: u128 = 0;
        let mut sum_cpu_sq: u128 = 0;

        for tcb in self.iter_tasks() {
            total_tasks += 1;
            let cpu = tcb.metrics.total_cpu_ticks as u128;
            sum_cpu += cpu;
            sum_cpu_sq += cpu * cpu;

            if let Some(resp) = tcb.metrics.response_time() {
                sum_response += resp;
                responded_tasks += 1;
            }
            if tcb.state == TaskState::Terminated {
                completed_tasks += 1;
                sum_wait += tcb.metrics.total_wait_ticks;
                if let Some(tat) = tcb.metrics.turnaround_time() {
                    sum_turnaround += tat;
                }
            }
        }

        let avg_wait_x10 = if completed_tasks > 0 {
            (sum_wait * 10) / (completed_tasks as u64)
        } else {
            0
        };
        let avg_turnaround_x10 = if completed_tasks > 0 {
            (sum_turnaround * 10) / (completed_tasks as u64)
        } else {
            0
        };
        let avg_response_x10 = if responded_tasks > 0 {
            (sum_response * 10) / responded_tasks
        } else {
            0
        };

        // Jain's Fairness Index = (sum(x_i))^2 / (n * sum(x_i^2)), scaled ×1000
        let jains_fairness_x1000 = if total_tasks > 0 && sum_cpu_sq > 0 {
            let num = sum_cpu * sum_cpu * 1000;
            let den = (total_tasks as u128) * sum_cpu_sq;
            (num / den) as u64
        } else {
            0
        };

        SchedulerSummary {
            total_ticks: self.ticks,
            active_ticks: self.active_ticks,
            idle_ticks: self.idle_ticks,
            total_tasks,
            completed_tasks,
            context_switches: self.context_switches,
            preemptions: self.preemptions,
            voluntary_yields: self.voluntary_yields,
            quantum_adjustments: self.quantum_adjustments,
            avg_wait_x10,
            avg_turnaround_x10,
            avg_response_x10,
            jains_fairness_x1000,
        }
    }
}
