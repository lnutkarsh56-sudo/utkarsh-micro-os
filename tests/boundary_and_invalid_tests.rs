//! Host-side boundary condition (TC3) and invalid operation (TC5) test matrix.

use utkarsh_micro_os::memory::{AllocError, BumpAllocator};
use utkarsh_micro_os::scheduler::{
    DynamicQuantumConfig, QueueError, Scheduler, SchedulerError, SchedulingPolicy, TickOutcome,
};
use utkarsh_micro_os::task::{TaskError, TaskId, WorkloadHint};

#[test]
fn boundary_minimum_quantum_one_preempts_every_single_tick() {
    let mut sched: Scheduler<4> =
        Scheduler::new(SchedulingPolicy::StaticRoundRobin { quantum: 1 }).unwrap();
    let t1 = sched.spawn_task("a", WorkloadHint::CpuBound, None, 0).unwrap();
    let t2 = sched.spawn_task("b", WorkloadHint::CpuBound, None, 0).unwrap();

    sched.dispatch_next().unwrap();
    assert!(matches!(
        sched.on_timer_tick(),
        TickOutcome::Preempted { from, to, .. } if from == t1 && to == t2
    ));
    assert!(matches!(
        sched.on_timer_tick(),
        TickOutcome::Preempted { from, to, .. } if from == t2 && to == t1
    ));
}

#[test]
fn invalid_scheduler_configs_and_operations_are_rejected() {
    // Zero static quantum
    assert!(matches!(
        Scheduler::<4>::new(SchedulingPolicy::StaticRoundRobin { quantum: 0 }),
        Err(SchedulerError::InvalidQuantumConfig)
    ));

    // Inverted dynamic quantum bounds (min > base)
    let bad_cfg = DynamicQuantumConfig {
        min_quantum: 6,
        base_quantum: 4,
        max_quantum: 10,
        high_load_threshold: 4,
        low_load_threshold: 2,
    };
    assert!(matches!(
        Scheduler::<4>::new(SchedulingPolicy::DynamicRoundRobin(bad_cfg)),
        Err(SchedulerError::InvalidQuantumConfig)
    ));

    // Yield / terminate / block when no task is running
    let mut sched: Scheduler<2> =
        Scheduler::new(SchedulingPolicy::StaticRoundRobin { quantum: 2 }).unwrap();
    assert_eq!(sched.yield_current(), Err(SchedulerError::NoRunningTask));
    assert_eq!(sched.terminate_current(), Err(SchedulerError::NoRunningTask));
    assert_eq!(sched.block_current(), Err(SchedulerError::NoRunningTask));
    assert_eq!(
        sched.unblock_task(TaskId(999)),
        Err(SchedulerError::Task(TaskError::TaskNotFound(TaskId(999))))
    );

    // Exceeding MAX_TASKS capacity
    sched.spawn_task("t1", WorkloadHint::Balanced, None, 0).unwrap();
    sched.spawn_task("t2", WorkloadHint::Balanced, None, 0).unwrap();
    assert_eq!(
        sched.spawn_task("t3", WorkloadHint::Balanced, None, 0),
        Err(SchedulerError::Task(TaskError::TaskTableFull))
    );
    let _ = QueueError::Full;
}

#[test]
fn invalid_memory_region_init_is_rejected() {
    let mut alloc = BumpAllocator::new_uninit();
    unsafe {
        assert_eq!(alloc.init(0, 1024), Err(AllocError::InvalidRegion));
        assert_eq!(alloc.init(0x1000, 0), Err(AllocError::InvalidRegion));
        assert_eq!(alloc.init(usize::MAX - 8, 64), Err(AllocError::InvalidRegion));
    }
}
