//! Integrated Bare-Metal Kernel Demonstration & CA-6 Verification Suite (TC1–TC6).
//!
//! Runs directly inside QEMU on x86_64 hardware (Limine boot, PIT IRQ0 100 Hz,
//! real x86_64 stack context switches, `IrqSpinLock` synchronization, and
//! `BumpAllocator` memory allocation) and emits verifiable evidence over COM1.

use core::sync::atomic::{AtomicU64, Ordering};

use crate::kernel::arch::halt_once;
use crate::kernel::runtime::{
    current_task_cpu_ticks, reset_experiment, run_until_all_terminated, spawn_kernel_task,
    yield_now, SCHEDULER,
};
use crate::memory::{AllocError, BumpAllocator, KERNEL_ALLOCATOR};
use crate::scheduler::{
    DynamicQuantumConfig, QueueError, ReadyQueue, SchedulerError, SchedulerSummary,
    SchedulingPolicy,
};
use crate::sync::IrqSpinLock;
use crate::task::{TaskControlBlock, TaskError, TaskId, TaskState, WorkloadHint};
use crate::timer::clock::SYSTEM_CLOCK;
use crate::timer::pit::{compute_divisor, PitError};

/// Shared counter protected by an interrupt-safe spinlock for TC4 concurrency testing.
static SHARED_PROTECTED_COUNTER: IrqSpinLock<u64> = IrqSpinLock::new(0);

/// Intentionally unsynchronized shared counter used in TC4A to demonstrate a
/// real lost-update race when a non-atomic read-modify-write is interrupted.
static UNSYNC_RACE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Counts total task work units completed across the current test run.
static WORK_UNITS_COMPLETED: AtomicU64 = AtomicU64::new(0);

/// Deterministic CPU-tick paced work: runs until THIS task has accrued `target_ticks`
/// of actual CPU service ticks recorded by hardware PIT IRQ0.
///
/// Using lock-free `current_task_cpu_ticks()` avoids missing tick edges when
/// `quantum == 1` and guarantees exact, repeatable CPU workloads across QEMU boots.
fn burn_pit_ticks(target_ticks: u64) {
    let start = current_task_cpu_ticks();
    while current_task_cpu_ticks().saturating_sub(start) < target_ticks {
        core::hint::spin_loop();
    }
}

/// CPU-bound worker: executes `arg` hardware PIT ticks continuously without yielding,
/// forcing real timer preemption by IRQ0.
fn cpu_bound_task(total_work_ticks: usize) {
    burn_pit_ticks(total_work_ticks as u64);
    WORK_UNITS_COMPLETED.fetch_add(total_work_ticks as u64, Ordering::SeqCst);
}

/// Interactive worker: executes `arg` short bursts of 1 PIT tick each and
/// cooperatively yields between bursts (modeling interactive / I/O-bound tasks).
fn interactive_task(burst_count: usize) {
    for _ in 0..burst_count {
        burn_pit_ticks(1);
        WORK_UNITS_COMPLETED.fetch_add(1, Ordering::SeqCst);
        yield_now();
    }
}

/// Balanced worker: alternates 3-tick bursts with voluntary yields.
fn balanced_task(burst_count: usize) {
    for _ in 0..burst_count {
        burn_pit_ticks(3);
        WORK_UNITS_COMPLETED.fetch_add(3, Ordering::SeqCst);
        yield_now();
    }
}

/// Unsynchronized worker (TC4A): performs a non-atomic read -> yield/preempt ->
/// write increment to visibly demonstrate lost updates without mutual exclusion.
fn unsync_race_task(increments: usize) {
    for _ in 0..increments {
        let snapshot = UNSYNC_RACE_COUNTER.load(Ordering::Relaxed);
        yield_now(); // Simulate preemption mid read-modify-write critical window
        UNSYNC_RACE_COUNTER.store(snapshot + 1, Ordering::Relaxed);
    }
}

/// Synchronization stress worker (TC4B): increments `SHARED_PROTECTED_COUNTER`
/// `arg` times across real timer ticks while holding `IrqSpinLock`, proving zero
/// lost updates under active hardware preemption.
fn sync_stress_task(increments: usize) {
    for i in 0..increments {
        {
            let mut guard = SHARED_PROTECTED_COUNTER.lock();
            *guard += 1;
        }
        if i % 50 == 0 {
            // Wait 1 PIT tick periodically so tasks genuinely interleave under preemption.
            burn_pit_ticks(1);
        }
    }
}

fn log_summary(exp: &str, policy: &str, s: &SchedulerSummary) {
    crate::kinfo!(
        "SCHED",
        "[{}] policy={} ticks={} switches={} preempts={} yields={} q_adj={} avg_wait={}.{} avg_tat={}.{} avg_resp={}.{} fairness={}.{:03}",
        exp,
        policy,
        s.total_ticks,
        s.context_switches,
        s.preemptions,
        s.voluntary_yields,
        s.quantum_adjustments,
        s.avg_wait_x10 / 10,
        s.avg_wait_x10 % 10,
        s.avg_turnaround_x10 / 10,
        s.avg_turnaround_x10 % 10,
        s.avg_response_x10 / 10,
        s.avg_response_x10 % 10,
        s.jains_fairness_x1000 / 1000,
        s.jains_fairness_x1000 % 1000
    );
    crate::ktrace!(
        "SUMMARY|exp={}|policy={}|ticks={}|tasks={}|completed={}|switches={}|preempts={}|yields={}|q_adj={}|avg_wait_x10={}|avg_tat_x10={}|avg_resp_x10={}|fairness_x1000={}",
        exp,
        policy,
        s.total_ticks,
        s.total_tasks,
        s.completed_tasks,
        s.context_switches,
        s.preemptions,
        s.voluntary_yields,
        s.quantum_adjustments,
        s.avg_wait_x10,
        s.avg_turnaround_x10,
        s.avg_response_x10,
        s.jains_fairness_x1000
    );

    // Emit per-task final metrics table for Python analysis.
    let sched = SCHEDULER.lock();
    for tcb in sched.iter_tasks() {
        let resp = tcb.metrics.response_time().unwrap_or(0);
        let tat = tcb.metrics.turnaround_time().unwrap_or(0);
        crate::ktrace!(
            "TASK_FINAL|exp={}|policy={}|task={}|name={}|hint={}|state={}|cpu={}|wait={}|resp={}|tat={}|switches_in={}|preempts={}|yields={}|final_q={}",
            exp,
            policy,
            tcb.id,
            tcb.name(),
            tcb.workload_hint.as_str(),
            tcb.state.as_str(),
            tcb.metrics.total_cpu_ticks,
            tcb.metrics.total_wait_ticks,
            resp,
            tat,
            tcb.metrics.context_switches_in,
            tcb.metrics.preemptions,
            tcb.metrics.voluntary_yields,
            tcb.current_quantum
        );
    }
}

/// Runs all integrated CA-6 bare-metal verification tests (TC1–TC5) inside QEMU.
/// Returns `true` if every assertion passes, `false` otherwise.
pub fn run_full_kernel_suite() -> bool {
    let mut all_passed = true;

    // -------------------------------------------------------------------------
    // TC1: Minimum Configuration (2 controlled CPU-bound tasks, Static RR Q=4)
    // -------------------------------------------------------------------------
    crate::kinfo!("TEST", "=== TC1: Minimum Configuration (2 Tasks, Static RR Q=4) ===");
    WORK_UNITS_COMPLETED.store(0, Ordering::SeqCst);
    reset_experiment("TC1_MIN_2TASK", SchedulingPolicy::StaticRoundRobin { quantum: 4 })
        .expect("TC1 reset");
    spawn_kernel_task("worker_alpha", WorkloadHint::CpuBound, cpu_bound_task, 12)
        .expect("spawn alpha");
    spawn_kernel_task("worker_beta", WorkloadHint::CpuBound, cpu_bound_task, 12)
        .expect("spawn beta");

    let tc1_summary = run_until_all_terminated();
    log_summary("TC1_MIN_2TASK", "STATIC_RR", &tc1_summary);
    let tc1_ok = tc1_summary.completed_tasks == 2
        && tc1_summary.preemptions >= 2
        && tc1_summary.context_switches >= 4
        && WORK_UNITS_COMPLETED.load(Ordering::SeqCst) == 24;
    crate::kinfo!("TEST", "TC1 RESULT: {}", if tc1_ok { "PASS" } else { "FAIL" });
    all_passed &= tc1_ok;

    // -------------------------------------------------------------------------
    // TC2A: Multiple Tasks (4 Mixed Tasks) — Baseline Static RR (Q=4)
    // -------------------------------------------------------------------------
    crate::kinfo!(
        "TEST",
        "=== TC2A: 4 Mixed Tasks -- Baseline Static Round Robin (Q=4) ==="
    );
    WORK_UNITS_COMPLETED.store(0, Ordering::SeqCst);
    reset_experiment(
        "TC2A_STATIC_RR",
        SchedulingPolicy::StaticRoundRobin { quantum: 4 },
    )
    .expect("TC2A reset");
    spawn_kernel_task("cpu_heavy_1", WorkloadHint::CpuBound, cpu_bound_task, 20)
        .expect("spawn cpu1");
    spawn_kernel_task("ui_interact", WorkloadHint::Interactive, interactive_task, 6)
        .expect("spawn ui");
    spawn_kernel_task("cpu_heavy_2", WorkloadHint::CpuBound, cpu_bound_task, 20)
        .expect("spawn cpu2");
    spawn_kernel_task("io_balanced", WorkloadHint::Balanced, balanced_task, 4)
        .expect("spawn io");

    let tc2a_summary = run_until_all_terminated();
    log_summary("TC2A_STATIC_RR", "STATIC_RR", &tc2a_summary);
    let tc2a_ok = tc2a_summary.completed_tasks == 4
        && tc2a_summary.preemptions >= 4
        && tc2a_summary.voluntary_yields >= 6;
    crate::kinfo!("TEST", "TC2A RESULT: {}", if tc2a_ok { "PASS" } else { "FAIL" });
    all_passed &= tc2a_ok;

    // -------------------------------------------------------------------------
    // TC2B: Multiple Tasks (EXACT SAME 4 Tasks) — Dynamic Quantum RR Specialization
    // -------------------------------------------------------------------------
    crate::kinfo!(
        "TEST",
        "=== TC2B: 4 Mixed Tasks -- Dynamic Quantum RR (min=2, base=4, max=10) ==="
    );
    let dyn_cfg = DynamicQuantumConfig {
        min_quantum: 2,
        base_quantum: 4,
        max_quantum: 10,
        high_load_threshold: 4,
        low_load_threshold: 2,
    };
    WORK_UNITS_COMPLETED.store(0, Ordering::SeqCst);
    reset_experiment(
        "TC2B_DYNAMIC_RR",
        SchedulingPolicy::DynamicRoundRobin(dyn_cfg),
    )
    .expect("TC2B reset");
    spawn_kernel_task("cpu_heavy_1", WorkloadHint::CpuBound, cpu_bound_task, 20)
        .expect("spawn cpu1");
    spawn_kernel_task("ui_interact", WorkloadHint::Interactive, interactive_task, 6)
        .expect("spawn ui");
    spawn_kernel_task("cpu_heavy_2", WorkloadHint::CpuBound, cpu_bound_task, 20)
        .expect("spawn cpu2");
    spawn_kernel_task("io_balanced", WorkloadHint::Balanced, balanced_task, 4)
        .expect("spawn io");

    let tc2b_summary = run_until_all_terminated();
    log_summary("TC2B_DYNAMIC_RR", "DYNAMIC_RR", &tc2b_summary);
    let tc2b_ok = tc2b_summary.completed_tasks == 4
        && tc2b_summary.quantum_adjustments >= 1
        && tc2b_summary.preemptions >= 2;
    crate::kinfo!(
        "TEST",
        "TC2B RESULT: {} (switches: Static={} vs Dynamic={}, q_adjustments={})",
        if tc2b_ok { "PASS" } else { "FAIL" },
        tc2a_summary.context_switches,
        tc2b_summary.context_switches,
        tc2b_summary.quantum_adjustments
    );
    all_passed &= tc2b_ok;

    // -------------------------------------------------------------------------
    // TC3: Boundary Case (Minimum Quantum Q=1 + Boundary Validations)
    // -------------------------------------------------------------------------
    crate::kinfo!("TEST", "=== TC3: Boundary Cases (Q=1, Min/Max PIT, Full Queue) ===");
    reset_experiment("TC3_BOUNDARY_Q1", SchedulingPolicy::StaticRoundRobin { quantum: 1 })
        .expect("TC3 reset");
    spawn_kernel_task("tiny_a", WorkloadHint::CpuBound, cpu_bound_task, 5).expect("spawn tiny_a");
    spawn_kernel_task("tiny_b", WorkloadHint::CpuBound, cpu_bound_task, 5).expect("spawn tiny_b");
    let tc3_summary = run_until_all_terminated();
    log_summary("TC3_BOUNDARY_Q1", "STATIC_RR", &tc3_summary);

    let pit_min_ok = compute_divisor(19).is_ok();
    let pit_max_ok = compute_divisor(1000).is_ok();
    let mut small_q: ReadyQueue<2> = ReadyQueue::new();
    let q_boundary_ok = small_q.enqueue(TaskId(1)).is_ok()
        && small_q.enqueue(TaskId(2)).is_ok()
        && small_q.enqueue(TaskId(3)) == Err(QueueError::Full);
    let tc3_ok =
        tc3_summary.completed_tasks == 2 && tc3_summary.preemptions >= 6 && pit_min_ok && pit_max_ok && q_boundary_ok;
    crate::kinfo!("TEST", "TC3 RESULT: {}", if tc3_ok { "PASS" } else { "FAIL" });
    all_passed &= tc3_ok;

    // -------------------------------------------------------------------------
    // TC4A: Shared-Resource Race Demonstration (Unsynchronized -> Lost Updates)
    // -------------------------------------------------------------------------
    crate::kinfo!(
        "TEST",
        "=== TC4A: Unsynchronized Shared-Resource Race Demo (2 Tasks x 3 RMW) ==="
    );
    UNSYNC_RACE_COUNTER.store(0, Ordering::SeqCst);
    reset_experiment(
        "TC4A_UNSYNC_RACE",
        SchedulingPolicy::StaticRoundRobin { quantum: 2 },
    )
    .expect("TC4A reset");
    spawn_kernel_task("race_a", WorkloadHint::Interactive, unsync_race_task, 3)
        .expect("spawn race_a");
    spawn_kernel_task("race_b", WorkloadHint::Interactive, unsync_race_task, 3)
        .expect("spawn race_b");
    let _tc4a_summary = run_until_all_terminated();
    let unsync_observed = UNSYNC_RACE_COUNTER.load(Ordering::SeqCst);
    let unsync_expected = 6u64;
    let race_demonstrated = unsync_observed < unsync_expected;
    crate::kinfo!(
        "SYNC",
        "Unsynchronized race demo: observed={} expected={} lost_updates={} (problem visibly reproduced={})",
        unsync_observed,
        unsync_expected,
        unsync_expected.saturating_sub(unsync_observed),
        race_demonstrated
    );
    crate::ktrace!(
        "RACE_DEMO|exp=TC4A_UNSYNC_RACE|observed={}|expected={}|lost={}",
        unsync_observed,
        unsync_expected,
        unsync_expected.saturating_sub(unsync_observed)
    );

    // -------------------------------------------------------------------------
    // TC4B: Stress Case (6 Preempted Tasks + Shared IrqSpinLock + Heap Stress)
    // -------------------------------------------------------------------------
    crate::kinfo!(
        "TEST",
        "=== TC4B: Stress & Synchronization (6 Tasks x 200 Locked Increments) ==="
    );
    *SHARED_PROTECTED_COUNTER.lock() = 0;
    SHARED_PROTECTED_COUNTER.reset_stats();
    reset_experiment(
        "TC4_STRESS_SYNC",
        SchedulingPolicy::DynamicRoundRobin(dyn_cfg),
    )
    .expect("TC4 reset");

    let task_count = 6usize;
    let inc_per_task = 200usize;
    let expected_total = (task_count * inc_per_task) as u64;
    let names = ["sync_t1", "sync_t2", "sync_t3", "sync_t4", "sync_t5", "sync_t6"];
    for name in names {
        spawn_kernel_task(name, WorkloadHint::Balanced, sync_stress_task, inc_per_task)
            .expect("spawn sync task");
    }

    let tc4_summary = run_until_all_terminated();
    log_summary("TC4_STRESS_SYNC", "DYNAMIC_RR", &tc4_summary);
    let observed_counter = *SHARED_PROTECTED_COUNTER.lock();
    let lock_stats = SHARED_PROTECTED_COUNTER.stats();
    let mem_stats_after_tasks = KERNEL_ALLOCATOR.stats();

    crate::kinfo!(
        "SYNC",
        "Protected counter: observed={} expected={} acquisitions={} contended={}",
        observed_counter,
        expected_total,
        lock_stats.acquisitions,
        lock_stats.contended_acquisitions
    );
    crate::kinfo!(
        "MEM",
        "Kernel BumpAllocator: used={}B peak={}B free={}B total_allocs={} resets={}",
        mem_stats_after_tasks.bytes_used,
        mem_stats_after_tasks.peak_bytes_used,
        mem_stats_after_tasks.bytes_free,
        mem_stats_after_tasks.total_allocations,
        mem_stats_after_tasks.arena_resets
    );
    crate::ktrace!(
        "SYNC_RESULT|exp=TC4_STRESS_SYNC|observed={}|expected={}|acquisitions={}|contended={}|spins={}",
        observed_counter,
        expected_total,
        lock_stats.acquisitions,
        lock_stats.contended_acquisitions,
        lock_stats.total_spins
    );
    crate::ktrace!(
        "MEM_STATS|exp=TC4_STRESS_SYNC|heap_size={}|bytes_used={}|peak_bytes={}|bytes_free={}|active={}|total_allocs={}|failed={}|resets={}",
        mem_stats_after_tasks.heap_size,
        mem_stats_after_tasks.bytes_used,
        mem_stats_after_tasks.peak_bytes_used,
        mem_stats_after_tasks.bytes_free,
        mem_stats_after_tasks.active_allocations,
        mem_stats_after_tasks.total_allocations,
        mem_stats_after_tasks.failed_allocations,
        mem_stats_after_tasks.arena_resets
    );

    let tc4_ok =
        race_demonstrated && tc4_summary.completed_tasks == task_count && observed_counter == expected_total;
    crate::kinfo!("TEST", "TC4 RESULT: {}", if tc4_ok { "PASS" } else { "FAIL" });
    all_passed &= tc4_ok;

    // -------------------------------------------------------------------------
    // TC5: Failure & Invalid Operation Cases (must reject safely without panic)
    // -------------------------------------------------------------------------
    crate::kinfo!(
        "TEST",
        "=== TC5: Controlled Failure & Invalid Operations ==="
    );
    // 5.1 Invalid task state transition: Terminated -> Ready
    let mut dummy_tcb =
        TaskControlBlock::new(TaskId(99), "invalid_t", WorkloadHint::Balanced, 0, 4, None, 0)
            .expect("create tcb");
    let _ = dummy_tcb.transition_to(TaskState::Ready);
    let _ = dummy_tcb.transition_to(TaskState::Running);
    let _ = dummy_tcb.transition_to(TaskState::Terminated);
    let invalid_trans_ok = matches!(
        dummy_tcb.transition_to(TaskState::Ready),
        Err(TaskError::InvalidTransition {
            from: TaskState::Terminated,
            to: TaskState::Ready
        })
    );

    // 5.2 Duplicate enqueue into ready queue
    let mut dup_q: ReadyQueue<4> = ReadyQueue::new();
    let _ = dup_q.enqueue(TaskId(7));
    let dup_reject_ok = dup_q.enqueue(TaskId(7)) == Err(QueueError::DuplicateTask(TaskId(7)));

    // 5.3 Invalid quantum configuration (min > base)
    let bad_dyn = DynamicQuantumConfig {
        min_quantum: 8,
        base_quantum: 4,
        max_quantum: 10,
        high_load_threshold: 4,
        low_load_threshold: 2,
    };
    let bad_cfg_ok = bad_dyn.validate() == Err(SchedulerError::InvalidQuantumConfig);

    // 5.4 Invalid PIT frequency (0 Hz and 5000 Hz)
    let bad_pit_ok = compute_divisor(0) == Err(PitError::ZeroFrequency)
        && matches!(compute_divisor(5000), Err(PitError::OutOfRange { .. }));

    // 5.5 Bump allocator invalid ops: zero size, non-power-of-two align, OOM
    let mut local_arena = [0u8; 256];
    let mut local_alloc = BumpAllocator::new_uninit();
    // SAFETY: `local_arena` is a valid 256-byte local array used exclusively inside this scope.
    unsafe {
        let _ = local_alloc.init(local_arena.as_mut_ptr() as usize, local_arena.len());
    }
    let alloc_zero_ok = local_alloc.allocate(0, 8) == Err(AllocError::ZeroSize);
    let alloc_align_ok = local_alloc.allocate(16, 3) == Err(AllocError::InvalidAlignment);
    let alloc_oom_ok = local_alloc.allocate(512, 8) == Err(AllocError::OutOfMemory);
    let alloc_valid = local_alloc.allocate(64, 16);
    let alloc_reclaim_ok = match alloc_valid {
        Ok(ptr) => local_alloc.deallocate(ptr) && local_alloc.stats().arena_resets == 1,
        Err(_) => false,
    };

    let tc5_ok = invalid_trans_ok
        && dup_reject_ok
        && bad_cfg_ok
        && bad_pit_ok
        && alloc_zero_ok
        && alloc_align_ok
        && alloc_oom_ok
        && alloc_reclaim_ok;
    crate::kinfo!(
        "TEST",
        "TC5 RESULT: {} (invalid_state={}, dup_q={}, bad_qcfg={}, bad_pit={}, alloc_err={}, reclaim={})",
        if tc5_ok { "PASS" } else { "FAIL" },
        invalid_trans_ok,
        dup_reject_ok,
        bad_cfg_ok,
        bad_pit_ok,
        alloc_zero_ok && alloc_align_ok && alloc_oom_ok,
        alloc_reclaim_ok
    );
    all_passed &= tc5_ok;

    // Pause briefly for 1 tick check on global timer stats
    let timer_stats = SYSTEM_CLOCK.stats();
    crate::kinfo!(
        "TIMER",
        "Final Hardware PIT stats: freq={}Hz total_ticks={} uptime={}ms",
        timer_stats.frequency_hz,
        timer_stats.total_ticks,
        timer_stats.uptime_ms
    );
    crate::ktrace!(
        "TIMER_FINAL|freq_hz={}|total_ticks={}|uptime_ms={}",
        timer_stats.frequency_hz,
        timer_stats.total_ticks,
        timer_stats.uptime_ms
    );

    // Avoid unused warning for halt_once helper
    let _ = halt_once as fn();

    all_passed
}
