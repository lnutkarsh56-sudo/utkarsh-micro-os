//! Host-side unit tests for Task Control Block (TCB), state transitions, and metrics.

use utkarsh_micro_os::task::{
    TaskContext, TaskControlBlock, TaskError, TaskId, TaskMetrics, TaskState, WorkloadHint,
};

#[test]
fn task_creation_sets_initial_fields() {
    let tcb = TaskControlBlock::new(
        TaskId(1),
        "worker_a",
        WorkloadHint::CpuBound,
        10,
        4,
        None,
        42,
    )
    .expect("valid task should be created");

    assert_eq!(tcb.id, TaskId(1));
    assert_eq!(tcb.name(), "worker_a");
    assert_eq!(tcb.state, TaskState::New);
    assert_eq!(tcb.current_quantum, 4);
    assert_eq!(tcb.arg, 42);
    assert_eq!(tcb.metrics.arrival_tick, 10);
    assert_eq!(tcb.remaining_quantum(), 4);
}

#[test]
fn task_rejects_empty_name() {
    let err = TaskControlBlock::new(TaskId(1), "", WorkloadHint::Balanced, 0, 4, None, 0)
        .err()
        .expect("empty name must be rejected");
    assert_eq!(err, TaskError::EmptyName);
}

#[test]
fn valid_task_state_lifecycle_transitions() {
    let mut tcb = TaskControlBlock::new(
        TaskId(2),
        "lifecycle",
        WorkloadHint::Interactive,
        0,
        4,
        None,
        0,
    )
    .unwrap();

    assert_eq!(tcb.transition_to(TaskState::Ready), Ok(()));
    assert_eq!(tcb.transition_to(TaskState::Running), Ok(()));
    assert_eq!(tcb.transition_to(TaskState::Blocked), Ok(()));
    assert_eq!(tcb.transition_to(TaskState::Ready), Ok(()));
    assert_eq!(tcb.transition_to(TaskState::Running), Ok(()));
    assert_eq!(tcb.transition_to(TaskState::Ready), Ok(()));
    assert_eq!(tcb.transition_to(TaskState::Running), Ok(()));
    assert_eq!(tcb.transition_to(TaskState::Terminated), Ok(()));
    assert_eq!(tcb.state, TaskState::Terminated);
}

#[test]
fn invalid_task_state_transitions_are_rejected() {
    let mut tcb = TaskControlBlock::new(
        TaskId(3),
        "bad_trans",
        WorkloadHint::CpuBound,
        0,
        4,
        None,
        0,
    )
    .unwrap();

    // New -> Running directly is illegal (must go through Ready)
    assert_eq!(
        tcb.transition_to(TaskState::Running),
        Err(TaskError::InvalidTransition {
            from: TaskState::New,
            to: TaskState::Running
        })
    );

    tcb.transition_to(TaskState::Ready).unwrap();
    tcb.transition_to(TaskState::Running).unwrap();
    tcb.transition_to(TaskState::Terminated).unwrap();

    // Terminated is a terminal state: cannot return to Ready or Running
    assert_eq!(
        tcb.transition_to(TaskState::Ready),
        Err(TaskError::InvalidTransition {
            from: TaskState::Terminated,
            to: TaskState::Ready
        })
    );
    assert_eq!(
        tcb.transition_to(TaskState::Running),
        Err(TaskError::InvalidTransition {
            from: TaskState::Terminated,
            to: TaskState::Running
        })
    );
}

#[test]
fn task_metrics_ewma_and_response_turnaround() {
    let mut m = TaskMetrics::new(5, 4);
    m.first_run_tick = Some(9);
    m.completion_tick = Some(25);
    assert_eq!(m.response_time(), Some(4));
    assert_eq!(m.turnaround_time(), Some(20));

    // First burst = 1 tick (voluntary yield) -> ewma_x10 = 10, streak = 0
    m.record_burst(1, false);
    assert_eq!(m.ewma_burst_x10, 10);
    assert_eq!(m.voluntary_yields, 1);
    assert_eq!(m.preempt_streak, 0);

    // Second burst = 5 ticks (preempted) -> ewma_x10 = (10 + 50)/2 = 30, streak = 1
    m.record_burst(5, true);
    assert_eq!(m.ewma_burst_x10, 30);
    assert_eq!(m.preemptions, 1);
    assert_eq!(m.preempt_streak, 1);

    // Voluntary yield resets preemption streak
    m.record_burst(1, false);
    assert_eq!(m.preempt_streak, 0);
}

#[test]
fn initial_stack_context_aligns_to_sysv_abi() {
    let mut stack = vec![0u8; 4096];
    let base = stack.as_mut_ptr() as usize;
    let fake_trampoline = 0xDEAD_BEEF_1234_5678usize;

    // SAFETY: `stack` is a valid, exclusively owned 4096-byte heap buffer.
    let ctx = unsafe { TaskContext::init_for_stack(base, stack.len(), fake_trampoline) }
        .expect("valid stack should initialize context");

    // `rsp` points to the entry slot; after `ret` pops 8 bytes, `rsp + 8` must be 8 mod 16.
    assert_eq!((ctx.rsp + 8) % 16, 8);
    // Verify trampoline address was written at `[ctx.rsp]`.
    let written = unsafe { *(ctx.rsp as *const u64) };
    assert_eq!(written, fake_trampoline as u64);
}
