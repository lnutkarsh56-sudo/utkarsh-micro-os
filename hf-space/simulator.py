"""
Utkarsh Micro-OS — Companion Scheduler Simulator Engine (Python).

NOTE: This is an educational companion simulator mirroring the Round Robin and
Dynamic Time Quantum policy implemented in the bare-metal x86_64 Rust kernel
(`src/scheduler/dynamic_quantum.rs` and `src/scheduler/engine.rs`). It is NOT
the actual bare-metal kernel.
"""

from __future__ import annotations

from collections import deque
from dataclasses import dataclass, field
from typing import Any

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt


@dataclass
class TaskSpec:
    name: str
    arrival: int
    burst: int
    yield_every: int = 0  # 0 = CPU-bound (never yields voluntarily); >0 = yields every N ticks


@dataclass
class DynamicConfig:
    min_quantum: int = 2
    base_quantum: int = 4
    max_quantum: int = 10
    high_load_threshold: int = 4
    low_load_threshold: int = 2

    def validate(self) -> None:
        if (
            self.min_quantum < 1
            or self.min_quantum > self.base_quantum
            or self.base_quantum > self.max_quantum
            or self.low_load_threshold < 1
            or self.low_load_threshold >= self.high_load_threshold
        ):
            raise ValueError(
                "Invalid dynamic quantum bounds: require 1 <= min <= base <= max and 1 <= low < high."
            )


@dataclass
class SimTask:
    tid: int
    name: str
    arrival: int
    total_burst: int
    yield_every: int
    remaining: int
    state: str = "NEW"
    first_run: int | None = None
    completion: int | None = None
    cpu_ticks: int = 0
    wait_ticks: int = 0
    switches_in: int = 0
    preemptions: int = 0
    voluntary_yields: int = 0
    ewma_burst_x10: int = 40
    preempt_streak: int = 0
    burst_since_yield: int = 0
    current_quantum: int = 4
    slice_used: int = 0

    def record_burst(self, ticks_used: int, preempted: bool) -> None:
        clamped = max(1, ticks_used)
        sample_x10 = clamped * 10
        if self.preemptions + self.voluntary_yields == 0:
            self.ewma_burst_x10 = sample_x10
        else:
            self.ewma_burst_x10 = (self.ewma_burst_x10 + sample_x10) // 2
        if preempted:
            self.preemptions += 1
            self.preempt_streak += 1
        else:
            self.voluntary_yields += 1
            self.preempt_streak = 0


def compute_dynamic_quantum(
    cfg: DynamicConfig, ready_len_after_dequeue: int, task: SimTask
) -> tuple[int, str]:
    """Exact Python mirror of `src/scheduler/dynamic_quantum.rs::compute_dynamic_quantum`."""
    runnable = ready_len_after_dequeue + 1
    ewma_x10 = task.ewma_burst_x10
    streak = task.preempt_streak

    if task.voluntary_yields > 0 and ewma_x10 <= cfg.base_quantum * 6:
        burst_ceil = (ewma_x10 + 9) // 10
        fitted = max(cfg.min_quantum, min(cfg.base_quantum, burst_ceil + 1))
        return fitted, "INTERACTIVE_BURST_FIT"

    if runnable >= cfg.high_load_threshold:
        overload = runnable - cfg.high_load_threshold + 1
        tightened = max(cfg.min_quantum, min(cfg.base_quantum, cfg.base_quantum - overload))
        return tightened, "HIGH_LOAD_TIGHTEN"

    if runnable <= cfg.low_load_threshold and streak >= 1:
        boost = streak * 2
        expanded = max(cfg.base_quantum, min(cfg.max_quantum, cfg.base_quantum + boost))
        return expanded, "LOW_LOAD_CPU_EXPAND"

    return max(cfg.min_quantum, min(cfg.max_quantum, cfg.base_quantum)), "BALANCED_BASE"


def run_simulation(
    specs: list[TaskSpec],
    mode: str = "dynamic",
    static_quantum: int = 4,
    dyn_cfg: DynamicConfig | None = None,
) -> dict[str, Any]:
    """Runs a discrete-tick Round Robin or Dynamic Quantum simulation."""
    if not specs:
        raise ValueError("At least one task is required.")
    if static_quantum < 1:
        raise ValueError("Static quantum must be >= 1.")

    cfg = dyn_cfg or DynamicConfig()
    cfg.validate()

    init_q = static_quantum if mode == "static" else cfg.base_quantum
    tasks = [
        SimTask(
            tid=i + 1,
            name=s.name.strip() or f"task_{i+1}",
            arrival=max(0, int(s.arrival)),
            total_burst=max(1, int(s.burst)),
            yield_every=max(0, int(s.yield_every)),
            remaining=max(1, int(s.burst)),
            ewma_burst_x10=init_q * 10,
            current_quantum=init_q,
        )
        for i, s in enumerate(specs)
    ]

    ready_q: deque[SimTask] = deque()
    current: SimTask | None = None
    tick = 0
    context_switches = 0
    quantum_adjustments = 0
    timeline: list[dict[str, Any]] = []
    trace_rows: list[dict[str, Any]] = []
    queue_depth_series: list[tuple[int, int]] = []

    seg_start = 0
    seg_reason = ""
    seg_q = init_q

    def admit_arrivals(now: int) -> None:
        for t in tasks:
            if t.state == "NEW" and t.arrival <= now:
                t.state = "READY"
                ready_q.append(t)

    def dispatch(now: int) -> SimTask | None:
        nonlocal context_switches, quantum_adjustments, seg_start, seg_reason, seg_q
        if not ready_q:
            return None
        nxt = ready_q.popleft()
        if mode == "static":
            q, reason = static_quantum, "STATIC_BASELINE"
        else:
            q, reason = compute_dynamic_quantum(cfg, len(ready_q), nxt)
        if nxt.current_quantum != q:
            quantum_adjustments += 1
        nxt.current_quantum = q
        nxt.slice_used = 0
        nxt.state = "RUNNING"
        if nxt.first_run is None:
            nxt.first_run = now
        nxt.switches_in += 1
        context_switches += 1
        seg_start = now
        seg_reason = reason
        seg_q = q
        trace_rows.append(
            {
                "Tick": now,
                "Event": "DISPATCH",
                "Task": f"T{nxt.tid} ({nxt.name})",
                "Quantum": q,
                "Reason": reason,
                "Ready Queue": ", ".join(f"T{r.tid}" for r in ready_q) or "(empty)",
            }
        )
        return nxt

    admit_arrivals(0)
    current = dispatch(0)

    safety_limit = sum(t.total_burst for t in tasks) + max(t.arrival for t in tasks) + 500
    while any(t.state != "TERMINATED" for t in tasks) and tick < safety_limit:
        queue_depth_series.append((tick, len(ready_q) + (1 if current else 0)))

        if current is None:
            tick += 1
            admit_arrivals(tick)
            current = dispatch(tick)
            continue

        # Execute 1 tick for current task
        tick += 1
        current.cpu_ticks += 1
        current.remaining -= 1
        current.slice_used += 1
        current.burst_since_yield += 1

        # Charge waiting ticks to all READY tasks
        for r in ready_q:
            r.wait_ticks += 1

        admit_arrivals(tick)

        # Check completion
        if current.remaining == 0:
            timeline.append(
                {
                    "tid": current.tid,
                    "task": f"T{current.tid} ({current.name})",
                    "start": seg_start,
                    "end": tick,
                    "quantum": seg_q,
                    "reason": seg_reason,
                }
            )
            current.record_burst(current.slice_used, preempted=False)
            current.state = "TERMINATED"
            current.completion = tick
            trace_rows.append(
                {
                    "Tick": tick,
                    "Event": "TERMINATE",
                    "Task": f"T{current.tid} ({current.name})",
                    "Quantum": current.current_quantum,
                    "Reason": "COMPLETED",
                    "Ready Queue": ", ".join(f"T{r.tid}" for r in ready_q) or "(empty)",
                }
            )
            current = dispatch(tick)
        # Check voluntary interactive yield
        elif current.yield_every > 0 and current.burst_since_yield >= current.yield_every:
            timeline.append(
                {
                    "tid": current.tid,
                    "task": f"T{current.tid} ({current.name})",
                    "start": seg_start,
                    "end": tick,
                    "quantum": seg_q,
                    "reason": seg_reason,
                }
            )
            current.burst_since_yield = 0
            current.record_burst(current.slice_used, preempted=False)
            current.state = "READY"
            ready_q.append(current)
            trace_rows.append(
                {
                    "Tick": tick,
                    "Event": "YIELD",
                    "Task": f"T{current.tid} ({current.name})",
                    "Quantum": current.current_quantum,
                    "Reason": "VOLUNTARY_YIELD",
                    "Ready Queue": ", ".join(f"T{r.tid}" for r in ready_q) or "(empty)",
                }
            )
            current = dispatch(tick)
        # Check quantum expiration -> preemption
        elif current.slice_used >= current.current_quantum:
            timeline.append(
                {
                    "tid": current.tid,
                    "task": f"T{current.tid} ({current.name})",
                    "start": seg_start,
                    "end": tick,
                    "quantum": seg_q,
                    "reason": seg_reason,
                }
            )
            current.record_burst(current.slice_used, preempted=True)
            current.state = "READY"
            ready_q.append(current)
            trace_rows.append(
                {
                    "Tick": tick,
                    "Event": "PREEMPT",
                    "Task": f"T{current.tid} ({current.name})",
                    "Quantum": current.current_quantum,
                    "Reason": "QUANTUM_EXPIRED",
                    "Ready Queue": ", ".join(f"T{r.tid}" for r in ready_q) or "(empty)",
                }
            )
            current = dispatch(tick)

    # Compute per-task and aggregate metrics
    per_task_rows = []
    sum_cpu = 0
    sum_cpu_sq = 0
    for t in tasks:
        resp = (t.first_run - t.arrival) if t.first_run is not None else 0
        tat = (t.completion - t.arrival) if t.completion is not None else 0
        sum_cpu += t.cpu_ticks
        sum_cpu_sq += t.cpu_ticks * t.cpu_ticks
        per_task_rows.append(
            {
                "Task": f"T{t.tid} ({t.name})",
                "Arrival": t.arrival,
                "CPU Ticks": t.cpu_ticks,
                "Waiting Time": t.wait_ticks,
                "Response Time": resp,
                "Turnaround Time": tat,
                "Switches In": t.switches_in,
                "Preemptions": t.preemptions,
                "Voluntary Yields": t.voluntary_yields,
                "Final Quantum": t.current_quantum,
            }
        )

    n = len(tasks)
    avg_wait = sum(r["Waiting Time"] for r in per_task_rows) / n
    avg_tat = sum(r["Turnaround Time"] for r in per_task_rows) / n
    avg_resp = sum(r["Response Time"] for r in per_task_rows) / n
    fairness = (sum_cpu * sum_cpu) / (n * sum_cpu_sq) if sum_cpu_sq > 0 else 1.0

    return {
        "mode": mode,
        "total_ticks": tick,
        "context_switches": context_switches,
        "quantum_adjustments": quantum_adjustments,
        "avg_wait": round(avg_wait, 2),
        "avg_turnaround": round(avg_tat, 2),
        "avg_response": round(avg_resp, 2),
        "fairness": round(fairness, 4),
        "timeline": timeline,
        "trace": trace_rows,
        "per_task": per_task_rows,
        "queue_depth": queue_depth_series,
    }


def render_comparison_figure(static_res: dict[str, Any], dynamic_res: dict[str, Any]) -> plt.Figure:
    """Renders a 3-panel Matplotlib figure: Static Gantt, Dynamic Gantt, and Quantum + Queue Depth."""
    fig, (ax1, ax2, ax3) = plt.subplots(3, 1, figsize=(11.5, 8.2), dpi=120)
    colors = ["#2563eb", "#10b981", "#f59e0b", "#8b5cf6", "#ec4899", "#06b6d4", "#ef4444", "#14b8a6"]

    def draw_gantt(ax: plt.Axes, res: dict[str, Any], title: str) -> None:
        task_names = [r["Task"] for r in res["per_task"]]
        y_map = {name: i for i, name in enumerate(task_names)}
        for seg in res["timeline"]:
            y = y_map[seg["task"]]
            color = colors[(seg["tid"] - 1) % len(colors)]
            ax.barh(
                y,
                seg["end"] - seg["start"],
                left=seg["start"],
                height=0.58,
                color=color,
                edgecolor="white",
                linewidth=0.6,
            )
            if seg["end"] - seg["start"] >= 2:
                ax.text(
                    (seg["start"] + seg["end"]) / 2,
                    y,
                    f"Q={seg['quantum']}",
                    ha="center",
                    va="center",
                    color="white",
                    fontsize=7.5,
                    fontweight="bold",
                )
        ax.set_yticks(range(len(task_names)))
        ax.set_yticklabels(task_names, fontsize=8.5)
        ax.invert_yaxis()
        ax.set_xlabel("Simulated Tick")
        ax.set_title(title, fontsize=10, fontweight="bold")
        ax.grid(axis="x", alpha=0.35)

    draw_gantt(
        ax1,
        static_res,
        f"Static Round Robin Timeline (Switches={static_res['context_switches']}, Avg Resp={static_res['avg_response']}, Avg TAT={static_res['avg_turnaround']})",
    )
    draw_gantt(
        ax2,
        dynamic_res,
        f"Dynamic Quantum Round Robin Timeline (Switches={dynamic_res['context_switches']}, Q-Adj={dynamic_res['quantum_adjustments']}, Avg Resp={dynamic_res['avg_response']}, Avg TAT={dynamic_res['avg_turnaround']})",
    )

    q_t = [s["start"] for s in dynamic_res["timeline"]]
    q_v = [s["quantum"] for s in dynamic_res["timeline"]]
    qd_t = [p[0] for p in dynamic_res["queue_depth"]]
    qd_v = [p[1] for p in dynamic_res["queue_depth"]]

    ax3.step(q_t, q_v, where="post", color="#2563eb", linewidth=2.0, marker="o", markersize=4, label="Dynamic Quantum Q(t)")
    ax3.step(qd_t, qd_v, where="post", color="#f59e0b", linewidth=1.6, linestyle="--", label="Runnable Task Count (Load)")
    ax3.set_xlabel("Simulated Tick")
    ax3.set_ylabel("Ticks / Task Count")
    ax3.set_title("Dynamic Quantum Adaptation vs Runnable Queue Load (Simulator)", fontsize=10, fontweight="bold")
    ax3.legend(loc="upper right")
    ax3.grid(alpha=0.35)

    fig.tight_layout()
    return fig
