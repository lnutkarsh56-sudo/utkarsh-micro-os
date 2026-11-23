//! Host-side mechanism tests for Round Robin scheduling, yields, blocking, and metrics.

use utkarsh_micro_os::scheduler::{Scheduler, SchedulingPolicy, TickOutcome};
use utkarsh_micro_os::task::{TaskId, TaskState, WorkloadHint};

#[test]
fn static_round_robin_alternates_two_tasks_every_quantum() {
    let mut sched: Scheduler<8> =
        Scheduler::new(SchedulingPolicy::StaticRoundRobin { quantum: 3 }).unwrap();

    let t1 = sched
        .spawn_task("alpha", WorkloadHint::CpuBound, None, 0)
        .unwrap();
    let t2 = sched
        .spawn_task("beta", WorkloadHint::CpuBound, None, 0)
        .unwrap();

    let d0 = sched.dispatch_next().expect("first dispatch");
    assert_eq!(d0.task_id, t1);
    assert_eq!(d0.decision.quantum, 3);

    // Ticks 1 & 2 continue T1; Tick 3 preempts T1 -> T2
    assert!(matches!(
        sched.on_timer_tick(),
        TickOutcome::Continue { running, .. } if running == t1
    ));
    assert!(matches!(
        sched.on_timer_tick(),
        TickOutcome::Continue { running, .. } if running == t1
    ));
    assert!(matches!(
        sched.on_timer_tick(),
        TickOutcome::Preempted { from, to, .. } if from == t1 && to == t2
    ));

    // Ticks 4 & 5 continue T2; Tick 6 preempts T2 -> T1
    assert!(matches!(
        sched.on_timer_tick(),
        TickOutcome::Continue { running, .. } if running == t2
    ));
    assert!(matches!(
        sched.on_timer_tick(),
        TickOutcome::Continue { running, .. } if running == t2
    ));
    assert!(matches!(
        sched.on_timer_tick(),
        TickOutcome::Preempted { from, to, .. } if from == t2 && to == t1
    ));

    // Equal CPU ticks -> perfect Jain's fairness index (1.000 = 1000)
    let summary = sched.summary();
    assert_eq!(summary.preemptions, 2);
    assert_eq!(summary.jains_fairness_x1000, 1000);
}

#[test]
fn cooperative_yield_and_block_unblock_work_cleanly() {
    let mut sched: Scheduler<8> =
        Scheduler::new(SchedulingPolicy::StaticRoundRobin { quantum: 5 }).unwrap();

    let t1 = sched
        .spawn_task("interactive", WorkloadHint::Interactive, None, 0)
        .unwrap();
    let t2 = sched
        .spawn_task("worker", WorkloadHint::CpuBound, None, 0)
        .unwrap();

    sched.dispatch_next().unwrap();
    assert_eq!(sched.current_task_id(), Some(t1));

    // Run 1 tick then yield voluntarily
    sched.on_timer_tick();
    let (from, next) = sched.yield_current().unwrap();
    assert_eq!(from, t1);
    assert_eq!(next.task_id, t2);
    assert_eq!(sched.get_task(t1).unwrap().metrics.voluntary_yields, 1);

    // Block T2 -> T1 becomes running again
    let (blocked_id, resumed) = sched.block_current().unwrap();
    assert_eq!(blocked_id, t2);
    assert_eq!(sched.get_task(t2).unwrap().state, TaskState::Blocked);
    assert_eq!(resumed.unwrap().task_id, t1);

    // Unblock T2 -> T2 returns to Ready queue
    sched.unblock_task(t2).unwrap();
    assert_eq!(sched.get_task(t2).unwrap().state, TaskState::Ready);
    assert!(sched.ready_queue().contains(t2));
}

#[test]
fn task_termination_records_completion_and_drains_ready_queue() {
    let mut sched: Scheduler<4> =
        Scheduler::new(SchedulingPolicy::StaticRoundRobin { quantum: 2 }).unwrap();

    let t1 = sched
        .spawn_task("one", WorkloadHint::Balanced, None, 0)
        .unwrap();
    let t2 = sched
        .spawn_task("two", WorkloadHint::Balanced, None, 0)
        .unwrap();

    sched.dispatch_next().unwrap();
    sched.on_timer_tick();
    let (done1, next1) = sched.terminate_current().unwrap();
    assert_eq!(done1, t1);
    assert_eq!(next1.unwrap().task_id, t2);
    assert_eq!(sched.get_task(t1).unwrap().state, TaskState::Terminated);

    sched.on_timer_tick();
    let (done2, next2) = sched.terminate_current().unwrap();
    assert_eq!(done2, t2);
    assert!(next2.is_none());
    assert!(sched.all_tasks_terminated());
    assert_eq!(sched.summary().completed_tasks, 2);
    assert_eq!(sched.current_task_id(), None);
    let _ = TaskId(1);
}
