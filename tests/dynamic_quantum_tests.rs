//! Host-side tests for CA-6 Specialization: Dynamic Time Quantum Round Robin.

use utkarsh_micro_os::scheduler::{
    compute_dynamic_quantum, DynamicQuantumConfig, QuantumReason, Scheduler, SchedulerError,
    SchedulingPolicy, TickOutcome,
};
use utkarsh_micro_os::task::{TaskMetrics, WorkloadHint};

#[test]
fn dynamic_quantum_tightens_under_high_load() {
    let cfg = DynamicQuantumConfig::default(); // min=2, base=4, max=10, high=4, low=2
    let metrics = TaskMetrics::new(0, 4);

    // ready_queue_len = 4 -> total runnable = 5 >= high_load_threshold(4)
    let decision = compute_dynamic_quantum(&cfg, 4, &metrics);
    assert_eq!(decision.reason, QuantumReason::HighLoadTighten);
    assert!(decision.quantum < cfg.base_quantum);
    assert!(decision.quantum >= cfg.min_quantum);
}

#[test]
fn dynamic_quantum_expands_for_cpu_bound_streak_under_low_load() {
    let cfg = DynamicQuantumConfig::default();
    let mut metrics = TaskMetrics::new(0, 4);
    metrics.record_burst(4, true); // streak=1
    metrics.record_burst(6, true); // streak=2

    // ready_queue_len = 1 -> total runnable = 2 <= low_load_threshold(2)
    let decision = compute_dynamic_quantum(&cfg, 1, &metrics);
    assert_eq!(decision.reason, QuantumReason::LowLoadCpuExpand);
    assert_eq!(decision.quantum, 8); // base 4 + 2*2 = 8 <= max 10
}

#[test]
fn dynamic_quantum_fits_short_interactive_bursts() {
    let cfg = DynamicQuantumConfig::default();
    let mut metrics = TaskMetrics::new(0, 4);
    metrics.record_burst(1, false); // voluntary yield after 1 tick

    let decision = compute_dynamic_quantum(&cfg, 2, &metrics);
    assert_eq!(decision.reason, QuantumReason::InteractiveBurstFit);
    assert_eq!(decision.quantum, 2); // burst_ceil(1) + 1 = 2
}

#[test]
fn dynamic_quantum_respects_clamping_bounds() {
    let cfg = DynamicQuantumConfig::default();
    let mut extreme = TaskMetrics::new(0, 4);
    for _ in 0..20 {
        extreme.record_burst(10, true);
    }

    let d_max = compute_dynamic_quantum(&cfg, 0, &extreme);
    assert_eq!(d_max.quantum, cfg.max_quantum);

    let d_min = compute_dynamic_quantum(&cfg, 50, &TaskMetrics::new(0, 4));
    assert_eq!(d_min.quantum, cfg.min_quantum);
}

#[test]
fn dynamic_rr_reduces_context_switches_on_low_load_cpu_workload_vs_static_rr() {
    fn run_two_cpu_tasks(policy: SchedulingPolicy) -> (u64, u64) {
        let mut sched: Scheduler<8> = Scheduler::new(policy).unwrap();
        let t1 = sched
            .spawn_task("cpu1", WorkloadHint::CpuBound, None, 0)
            .unwrap();
        let _t2 = sched
            .spawn_task("cpu2", WorkloadHint::CpuBound, None, 0)
            .unwrap();
        let mut rem = [24u64, 24u64];

        sched.dispatch_next().unwrap();
        while !sched.all_tasks_terminated() {
            let curr = sched.current_task_id().unwrap();
            let idx = if curr == t1 { 0 } else { 1 };
            if rem[idx] == 0 {
                let _ = sched.terminate_current();
                continue;
            }
            rem[idx] -= 1;
            let _ = sched.on_timer_tick();
            if rem[idx] == 0 && sched.current_task_id() == Some(curr) {
                let _ = sched.terminate_current();
            }
        }
        let s = sched.summary();
        (s.context_switches, s.quantum_adjustments)
    }

    let (static_switches, static_adj) =
        run_two_cpu_tasks(SchedulingPolicy::StaticRoundRobin { quantum: 4 });
    let (dyn_switches, dyn_adj) = run_two_cpu_tasks(SchedulingPolicy::DynamicRoundRobin(
        DynamicQuantumConfig::default(),
    ));

    assert_eq!(static_adj, 0);
    assert!(dyn_adj >= 1, "dynamic policy must adapt quantum");
    assert!(
        dyn_switches < static_switches,
        "dynamic RR ({}) should perform fewer context switches than static RR ({}) on low-load CPU-bound tasks",
        dyn_switches,
        static_switches
    );
    let _ = TickOutcome::Idle;
    let _ = SchedulerError::InvalidQuantumConfig;
}
