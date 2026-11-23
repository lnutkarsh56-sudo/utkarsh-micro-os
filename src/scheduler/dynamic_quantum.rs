//! CA-6 Scheduler Engineering Specialization: Dynamic Time Quantum Algorithm.
//!
//! # Engineering Motivation
//! Classical Round Robin uses a fixed time quantum $Q$:
//! - Too small $Q$ → high context-switch overhead and wasted CPU cycles.
//! - Too large $Q$ → degenerates toward FCFS, hurting interactive response time.
//!
//! **Utkarsh Micro-OS** adapts $Q$ dynamically on every dispatch using two
//! real-time kernel signals (pure integer arithmetic, zero floating-point):
//! 1. **System Load ($L$):** Total runnable tasks (`ready_queue_len + 1`).
//!    - High load ($L \ge \text{high\_load\_threshold}$) tightens $Q$ toward
//!      `min_quantum` to bound worst-case response delay $O(L \cdot Q)$.
//!    - Low load ($L \le \text{low\_load\_threshold}$) permits expanding $Q$ up to
//!      `max_quantum` for CPU-bound tasks, slashing context-switch overhead.
//! 2. **Observed Per-Task Burst Behaviour (EWMA & Preemption Streak):**
//!    - Tasks that yield voluntarily with short EWMA bursts receive a tightly
//!      fitted quantum (`InteractiveBurstFit`) so short bursts finish cleanly.
//!    - Tasks preempted repeatedly under low load expand gradually by `+2` ticks
//!      per consecutive preemption up to `max_quantum` (`LowLoadCpuExpand`).

use crate::scheduler::engine::SchedulerError;
use crate::task::TaskMetrics;

/// Configuration bounds for dynamic time quantum calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynamicQuantumConfig {
    /// Minimum permitted time quantum in ticks (must be >= 1).
    pub min_quantum: u64,
    /// Baseline nominal time quantum in ticks.
    pub base_quantum: u64,
    /// Maximum permitted time quantum in ticks.
    pub max_quantum: u64,
    /// Runnable-task count at or above which quantum tightens for responsiveness.
    pub high_load_threshold: usize,
    /// Runnable-task count at or below which CPU-bound streaks expand quantum.
    pub low_load_threshold: usize,
}

impl Default for DynamicQuantumConfig {
    fn default() -> Self {
        Self {
            min_quantum: 2,
            base_quantum: 4,
            max_quantum: 10,
            high_load_threshold: 4,
            low_load_threshold: 2,
        }
    }
}

impl DynamicQuantumConfig {
    /// Validates configuration invariants (`1 <= min <= base <= max` and
    /// `low_load_threshold < high_load_threshold`).
    pub const fn validate(&self) -> Result<(), SchedulerError> {
        if self.min_quantum == 0
            || self.min_quantum > self.base_quantum
            || self.base_quantum > self.max_quantum
            || self.low_load_threshold == 0
            || self.low_load_threshold >= self.high_load_threshold
        {
            return Err(SchedulerError::InvalidQuantumConfig);
        }
        Ok(())
    }
}

/// Explains *why* the dynamic scheduler selected a given time quantum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantumReason {
    /// Static Round Robin baseline (no dynamic adaptation).
    StaticBaseline,
    /// Short-burst interactive task fitted closely to its EWMA burst.
    InteractiveBurstFit,
    /// High ready-queue load tightened quantum to bound response time.
    HighLoadTighten,
    /// Low ready-queue load expanded quantum for CPU-bound streak to cut overhead.
    LowLoadCpuExpand,
    /// Moderate load / neutral history used base quantum.
    BalancedBase,
}

impl QuantumReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            QuantumReason::StaticBaseline => "STATIC_BASELINE",
            QuantumReason::InteractiveBurstFit => "INTERACTIVE_BURST_FIT",
            QuantumReason::HighLoadTighten => "HIGH_LOAD_TIGHTEN",
            QuantumReason::LowLoadCpuExpand => "LOW_LOAD_CPU_EXPAND",
            QuantumReason::BalancedBase => "BALANCED_BASE",
        }
    }
}

/// Complete record of a single quantum calculation for logging and analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuantumDecision {
    pub quantum: u64,
    pub reason: QuantumReason,
    pub runnable_count: usize,
    pub ewma_burst_x10: u64,
    pub preempt_streak: u32,
}

/// Computes the next time quantum for a task being dispatched.
///
/// Pure deterministic function with strict clamping to `[min_quantum, max_quantum]`.
pub fn compute_dynamic_quantum(
    cfg: &DynamicQuantumConfig,
    ready_queue_len_after_dequeue: usize,
    metrics: &TaskMetrics,
) -> QuantumDecision {
    // Total runnable tasks = this dispatched task + tasks still waiting in ready queue.
    let runnable = ready_queue_len_after_dequeue.saturating_add(1);
    let ewma_x10 = metrics.ewma_burst_x10;
    let streak = metrics.preempt_streak;

    // 1. Short-burst interactive detection: task voluntarily yielded and its EWMA
    //    burst is at most 60% of the base quantum.
    if metrics.voluntary_yields > 0 && ewma_x10 <= cfg.base_quantum.saturating_mul(6) {
        let burst_ceil = ewma_x10.saturating_add(9) / 10;
        let fitted = burst_ceil
            .saturating_add(1)
            .clamp(cfg.min_quantum, cfg.base_quantum);
        return QuantumDecision {
            quantum: fitted,
            reason: QuantumReason::InteractiveBurstFit,
            runnable_count: runnable,
            ewma_burst_x10: ewma_x10,
            preempt_streak: streak,
        };
    }

    // 2. High contention load: tighten quantum toward min_quantum so waiting tasks
    //    get CPU service quickly (bounds turnaround/response latency).
    if runnable >= cfg.high_load_threshold {
        let overload = (runnable - cfg.high_load_threshold + 1) as u64;
        let tightened = cfg
            .base_quantum
            .saturating_sub(overload)
            .clamp(cfg.min_quantum, cfg.base_quantum);
        return QuantumDecision {
            quantum: tightened,
            reason: QuantumReason::HighLoadTighten,
            runnable_count: runnable,
            ewma_burst_x10: ewma_x10,
            preempt_streak: streak,
        };
    }

    // 3. Low contention + sustained CPU-bound execution: expand quantum gradually
    //    (+2 ticks per consecutive preemption) up to max_quantum to amortize
    //    context-switch overhead when few tasks compete.
    if runnable <= cfg.low_load_threshold && streak >= 1 {
        let boost = (streak as u64).saturating_mul(2);
        let expanded = cfg
            .base_quantum
            .saturating_add(boost)
            .clamp(cfg.base_quantum, cfg.max_quantum);
        return QuantumDecision {
            quantum: expanded,
            reason: QuantumReason::LowLoadCpuExpand,
            runnable_count: runnable,
            ewma_burst_x10: ewma_x10,
            preempt_streak: streak,
        };
    }

    // 4. Balanced nominal operating point.
    QuantumDecision {
        quantum: cfg.base_quantum.clamp(cfg.min_quantum, cfg.max_quantum),
        reason: QuantumReason::BalancedBase,
        runnable_count: runnable,
        ewma_burst_x10: ewma_x10,
        preempt_streak: streak,
    }
}
