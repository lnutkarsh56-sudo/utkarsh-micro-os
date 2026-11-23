//! Bare-metal kernel scheduler runtime bridging hardware PIT IRQ0 interrupts,
//! `BumpAllocator`-allocated task stacks, and x86_64 `switch_context`.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use crate::drivers::pic;
use crate::kernel::arch::{disable_interrupts, enable_interrupts, interrupts_enabled};
use crate::memory::KERNEL_ALLOCATOR;
use crate::scheduler::{Scheduler, SchedulerError, SchedulerSummary, SchedulingPolicy, TickOutcome};
use crate::sync::IrqSpinLock;
use crate::task::context::switch_context;
use crate::task::{TaskContext, TaskId, WorkloadHint};
use crate::timer::clock::SYSTEM_CLOCK;

/// Maximum concurrent tasks managed by the kernel scheduler table.
pub const MAX_KERNEL_TASKS: usize = 16;

/// Size in bytes of each kernel task's dedicated execution stack (16 KiB).
pub const KERNEL_TASK_STACK_SIZE: usize = 16 * 1024;

/// Global interrupt-safe kernel scheduler.
pub static SCHEDULER: IrqSpinLock<Scheduler<MAX_KERNEL_TASKS>> =
    IrqSpinLock::new(Scheduler::new_const_default());

/// Tracks whether a multi-task scheduling experiment is actively running.
static SCHEDULER_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Lock-free mirror of the currently running task's ID (0 = none).
static CURRENT_TASK_ID_ATOMIC: AtomicU32 = AtomicU32::new(0);

/// Lock-free per-task CPU tick counters indexed by `(TaskId.0 - 1)`.
/// Updated in `on_pit_irq0()` so tasks can inspect their exact CPU progress
/// without acquiring `SCHEDULER` (and therefore without disabling interrupts).
static TASK_CPU_TICKS: [AtomicU64; MAX_KERNEL_TASKS] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];

/// Returns the currently executing task's exact CPU ticks accrued so far (lock-free).
pub fn current_task_cpu_ticks() -> u64 {
    let raw = CURRENT_TASK_ID_ATOMIC.load(Ordering::Acquire);
    if raw == 0 {
        return 0;
    }
    let idx = (raw - 1) as usize;
    if idx < MAX_KERNEL_TASKS {
        TASK_CPU_TICKS[idx].load(Ordering::Acquire)
    } else {
        0
    }
}

/// Tag identifying the current experiment in machine-parseable `TRACE|` records.
static EXPERIMENT_TAG: IrqSpinLock<&'static str> = IrqSpinLock::new("BOOT");

/// Saved CPU context of the kernel bootstrapper while tasks execute.
/// Accessed exclusively with interrupts disabled when entering/exiting a run.
static mut BOOT_CONTEXT: TaskContext = TaskContext::empty();

/// Resets the global scheduler with a new policy and resets kernel heap stacks
/// between isolated CA-6 experiments.
pub fn reset_experiment(tag: &'static str, policy: SchedulingPolicy) -> Result<(), SchedulerError> {
    disable_interrupts();
    SCHEDULER_ACTIVE.store(false, Ordering::SeqCst);
    CURRENT_TASK_ID_ATOMIC.store(0, Ordering::SeqCst);
    for slot in &TASK_CPU_TICKS {
        slot.store(0, Ordering::SeqCst);
    }
    *EXPERIMENT_TAG.lock() = tag;
    SCHEDULER.lock().reset(policy)?;
    // SAFETY: No tasks are running (`SCHEDULER_ACTIVE == false`) and all prior
    // tasks have terminated before resetting the stack arena.
    unsafe {
        KERNEL_ALLOCATOR.force_reset();
    }
    Ok(())
}

/// Allocates a real 16 KiB kernel stack from `KERNEL_ALLOCATOR`, prepares its
/// initial x86_64 stack frame pointing to [`task_entry_trampoline`], and
/// enqueues the task into the global FIFO ready queue.
pub fn spawn_kernel_task(
    name: &str,
    workload_hint: WorkloadHint,
    entry: fn(usize),
    arg: usize,
) -> Result<TaskId, SchedulerError> {
    let stack_base = KERNEL_ALLOCATOR
        .alloc_stack(KERNEL_TASK_STACK_SIZE)
        .map_err(|_| SchedulerError::Task(crate::task::TaskError::InvalidStack))?;

    // SAFETY: `stack_base` is a newly allocated, 16-byte aligned, exclusively
    // owned `KERNEL_TASK_STACK_SIZE`-byte buffer from `KERNEL_ALLOCATOR`.
    let initial_ctx = unsafe {
        TaskContext::init_for_stack(
            stack_base,
            KERNEL_TASK_STACK_SIZE,
            task_entry_trampoline as *const () as usize,
        )?
    };

    let mut sched = SCHEDULER.lock();
    let id = sched.spawn_task(name, workload_hint, Some(entry), arg)?;
    if let Some(tcb) = sched.get_task_mut(id) {
        tcb.attach_stack(stack_base, KERNEL_TASK_STACK_SIZE, initial_ctx)?;
    }
    let q_len = sched.ready_queue().len();
    let policy_name = sched.policy().name();
    drop(sched);

    let tag = *EXPERIMENT_TAG.lock();
    crate::ktrace!(
        "SPAWN|exp={}|policy={}|task={}|name={}|hint={}|stack={:#x}|ready_len={}",
        tag,
        policy_name,
        id,
        name,
        workload_hint.as_str(),
        stack_base,
        q_len
    );
    Ok(id)
}

/// Entry trampoline executed on every task's very first dispatch.
///
/// Interrupts are disabled upon arrival from `switch_context`; this trampoline
/// fetches the task's Rust entry function, enables hardware interrupts (`sti`),
/// executes the task body, and cleanly terminates the task on return.
extern "C" fn task_entry_trampoline() -> ! {
    let (entry_opt, arg) = {
        let sched = SCHEDULER.lock();
        match sched.current_task_id().and_then(|id| sched.get_task(id)) {
            Some(tcb) => (tcb.entry, tcb.arg),
            None => (None, 0),
        }
    };

    // Enable hardware PIT IRQ0 preemption before executing the task body.
    enable_interrupts();

    if let Some(entry_fn) = entry_opt {
        entry_fn(arg);
    }

    exit_current_task();
}

/// Starts preemptive timer-driven execution of all spawned tasks and blocks
/// (via context switch into the first ready task) until every task terminates.
pub fn run_until_all_terminated() -> SchedulerSummary {
    disable_interrupts();

    let (first_ctx_ptr, first_info, policy_name) = {
        let mut sched = SCHEDULER.lock();
        let policy_name = sched.policy().name();
        let Some(info) = sched.dispatch_next() else {
            return sched.summary();
        };
        let Some(ptr) = sched.task_context_ptr(info.task_id) else {
            return sched.summary();
        };
        (ptr as *const TaskContext, info, policy_name)
    };

    let tag = *EXPERIMENT_TAG.lock();
    crate::ktrace!(
        "DISPATCH|exp={}|policy={}|tick={}|task={}|quantum={}|reason={}|runnable={}",
        tag,
        policy_name,
        first_info.tick,
        first_info.task_id,
        first_info.decision.quantum,
        first_info.decision.reason.as_str(),
        first_info.decision.runnable_count
    );

    SCHEDULER_ACTIVE.store(true, Ordering::SeqCst);
    CURRENT_TASK_ID_ATOMIC.store(first_info.task_id.0, Ordering::Release);

    // SAFETY: Interrupts are disabled, no spinlock is held, `BOOT_CONTEXT` is
    // valid writable static storage, and `first_ctx_ptr` was initialized via
    // `TaskContext::init_for_stack`. Execution resumes here once the final task
    // switches back to `BOOT_CONTEXT`.
    unsafe {
        switch_context(&raw mut BOOT_CONTEXT, first_ctx_ptr);
    }

    // All tasks have terminated; disable scheduler IRQ hook and collect summary.
    disable_interrupts();
    SCHEDULER_ACTIVE.store(false, Ordering::SeqCst);
    CURRENT_TASK_ID_ATOMIC.store(0, Ordering::Release);
    SCHEDULER.lock().summary()
}

/// Voluntarily yields the remainder of the current task's time slice to the next
/// ready task in the FIFO ready queue.
pub fn yield_now() {
    let irq_was_enabled = interrupts_enabled();
    disable_interrupts();

    let switch_plan = {
        let mut sched = SCHEDULER.lock();
        let policy_name = sched.policy().name();
        match sched.yield_current() {
            Ok((from_id, next_info)) => {
                let old_ptr = sched.task_context_ptr(from_id);
                let new_ptr = sched.task_context_ptr(next_info.task_id);
                Some((from_id, next_info, policy_name, old_ptr, new_ptr))
            }
            Err(_) => None,
        }
    };

    if let Some((from_id, next_info, policy_name, Some(old_ptr), Some(new_ptr))) = switch_plan {
        let tag = *EXPERIMENT_TAG.lock();
        crate::ktrace!(
            "YIELD|exp={}|policy={}|tick={}|from={}|to={}|quantum={}|reason={}|runnable={}",
            tag,
            policy_name,
            next_info.tick,
            from_id,
            next_info.task_id,
            next_info.decision.quantum,
            next_info.decision.reason.as_str(),
            next_info.decision.runnable_count
        );

        CURRENT_TASK_ID_ATOMIC.store(next_info.task_id.0, Ordering::Release);
        if from_id != next_info.task_id {
            // SAFETY: Interrupts are disabled and `SCHEDULER` lock has been released.
            unsafe {
                switch_context(old_ptr, new_ptr as *const TaskContext);
            }
        }
    }

    if irq_was_enabled {
        enable_interrupts();
    }
}

/// Marks the currently running task `Terminated` and switches to the next ready
/// task (or returns to `BOOT_CONTEXT` if all tasks have finished).
pub fn exit_current_task() -> ! {
    disable_interrupts();

    let (done_id, done_ticks, next_opt, old_ptr, new_ptr, policy_name, now_tick) = {
        let mut sched = SCHEDULER.lock();
        let policy_name = sched.policy().name();
        let now_tick = sched.ticks();
        let (done_id, next_opt) = sched
            .terminate_current()
            .expect("exit_current_task called without a running task");
        let done_ticks = sched
            .get_task(done_id)
            .map(|t| t.metrics.total_cpu_ticks)
            .unwrap_or(0);
        let old_ptr = sched
            .task_context_ptr(done_id)
            .expect("terminated task context exists");

        let new_ptr: *const TaskContext = match next_opt {
            Some(next_info) => sched
                .task_context_ptr(next_info.task_id)
                .expect("next task context exists") as *const TaskContext,
            None => &raw const BOOT_CONTEXT,
        };
        (
            done_id,
            done_ticks,
            next_opt,
            old_ptr,
            new_ptr,
            policy_name,
            now_tick,
        )
    };

    let tag = *EXPERIMENT_TAG.lock();
    crate::ktrace!(
        "TERMINATE|exp={}|policy={}|tick={}|task={}|cpu_ticks={}",
        tag,
        policy_name,
        now_tick,
        done_id,
        done_ticks
    );

    if let Some(next_info) = next_opt {
        CURRENT_TASK_ID_ATOMIC.store(next_info.task_id.0, Ordering::Release);
        crate::ktrace!(
            "DISPATCH|exp={}|policy={}|tick={}|task={}|quantum={}|reason={}|runnable={}",
            tag,
            policy_name,
            next_info.tick,
            next_info.task_id,
            next_info.decision.quantum,
            next_info.decision.reason.as_str(),
            next_info.decision.runnable_count
        );
    } else {
        SCHEDULER_ACTIVE.store(false, Ordering::SeqCst);
        CURRENT_TASK_ID_ATOMIC.store(0, Ordering::Release);
    }

    // SAFETY: Interrupts are disabled, no lock is held, and `new_ptr` points either
    // to the next ready task's valid `TaskContext` or back to `BOOT_CONTEXT`.
    unsafe {
        switch_context(old_ptr, new_ptr);
    }

    unreachable!("terminated task should never be resumed");
}

/// Real hardware PIT IRQ0 handler invoked by `idt::irq0_timer_stub` at 100 Hz.
///
/// Advances the global monotonic clock, acknowledges 8259A PIC EOI, and runs
/// preemptive Round Robin / Dynamic Quantum scheduling when active.
pub extern "C" fn on_pit_irq0() {
    let _global_tick = SYSTEM_CLOCK.advance();

    if !SCHEDULER_ACTIVE.load(Ordering::Acquire) {
        pic::end_of_interrupt(0);
        return;
    }

    let switch_info = {
        let mut sched = SCHEDULER.lock();
        let policy_name = sched.policy().name();
        let running_before = sched.current_task_id();
        let outcome = sched.on_timer_tick();
        let tick = sched.ticks();

        // Update lock-free CPU tick mirror for the task that received this tick.
        if let Some(rid) = running_before {
            let idx = (rid.0.saturating_sub(1)) as usize;
            if idx < MAX_KERNEL_TASKS {
                TASK_CPU_TICKS[idx].fetch_add(1, Ordering::Release);
            }
        }

        match outcome {
            TickOutcome::Preempted { from, to, decision } => {
                let old_ptr = sched.task_context_ptr(from);
                let new_ptr = sched.task_context_ptr(to);
                Some((from, to, decision, policy_name, tick, old_ptr, new_ptr))
            }
            TickOutcome::Continue { .. } | TickOutcome::Idle => None,
        }
    };

    if let Some((from, to, decision, policy_name, tick, Some(old_ptr), Some(new_ptr))) =
        switch_info
    {
        let tag = *EXPERIMENT_TAG.lock();
        crate::ktrace!(
            "PREEMPT|exp={}|policy={}|tick={}|from={}|to={}|quantum={}|reason={}|runnable={}|ewma_x10={}|streak={}",
            tag,
            policy_name,
            tick,
            from,
            to,
            decision.quantum,
            decision.reason.as_str(),
            decision.runnable_count,
            decision.ewma_burst_x10,
            decision.preempt_streak
        );

        CURRENT_TASK_ID_ATOMIC.store(to.0, Ordering::Release);
        // Acknowledge IRQ0 on the 8259A PIC right before context switch so the
        // serial TRACE write cannot cause an overlapping IRQ0 storm.
        pic::end_of_interrupt(0);

        if from != to {
            // SAFETY: Hardware interrupt gate ensures IF=0 and `SCHEDULER` lock
            // has been released above. Both contexts belong to `'static` TCB slots.
            unsafe {
                switch_context(old_ptr, new_ptr as *const TaskContext);
            }
        }
    } else {
        pic::end_of_interrupt(0);
    }
}
