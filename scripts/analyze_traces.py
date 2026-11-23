#!/usr/bin/env python3
"""
Utkarsh Micro-OS — Real Kernel Trace Parser, Repeatability Checker & Plot Generator.

Parses genuine `TRACE|...` lines captured over COM1 from QEMU bare-metal boots
(Run 1 and Run 2 for TC6 repeatability), exports structured CSV/JSON tables, and
generates Matplotlib figures in `results/`. Never fabricates data.
"""

from __future__ import annotations

import csv
import json
import sys
from pathlib import Path
from typing import Any

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np


def parse_trace_file(path: Path) -> dict[str, Any]:
    """Parses all `TRACE|...` events from a QEMU serial boot log."""
    if not path.exists():
        raise FileNotFoundError(f"Trace file not found: {path}")

    parsed: dict[str, Any] = {
        "source_file": str(path),
        "boot": {},
        "suite_status": "UNKNOWN",
        "timer_final": {},
        "sync_results": [],
        "mem_stats": [],
        "summaries": {},
        "tasks_final": [],
        "events": [],
    }

    with path.open("r", encoding="utf-8", errors="replace") as f:
        for raw_line in f:
            line = raw_line.strip()
            if not line.startswith("TRACE|"):
                continue
            parts = line.split("|")
            kind = parts[1]
            kv: dict[str, str] = {}
            for item in parts[2:]:
                if "=" in item:
                    k, v = item.split("=", 1)
                    kv[k] = v

            if kind == "BOOT_OK":
                parsed["boot"] = kv
            elif kind == "SUITE_RESULT":
                parsed["suite_status"] = kv.get("status", "UNKNOWN")
            elif kind == "TIMER_FINAL":
                parsed["timer_final"] = {k: int(v) for k, v in kv.items()}
            elif kind == "SYNC_RESULT":
                parsed["sync_results"].append(kv)
            elif kind == "MEM_STATS":
                parsed["mem_stats"].append(kv)
            elif kind == "SUMMARY":
                exp = kv["exp"]
                parsed["summaries"][exp] = {
                    "exp": exp,
                    "policy": kv["policy"],
                    "ticks": int(kv["ticks"]),
                    "tasks": int(kv["tasks"]),
                    "completed": int(kv["completed"]),
                    "switches": int(kv["switches"]),
                    "preempts": int(kv["preempts"]),
                    "yields": int(kv["yields"]),
                    "q_adj": int(kv["q_adj"]),
                    "avg_wait": int(kv["avg_wait_x10"]) / 10.0,
                    "avg_tat": int(kv["avg_tat_x10"]) / 10.0,
                    "avg_resp": int(kv["avg_resp_x10"]) / 10.0,
                    "fairness": int(kv["fairness_x1000"]) / 1000.0,
                }
            elif kind == "TASK_FINAL":
                parsed["tasks_final"].append(
                    {
                        "exp": kv["exp"],
                        "policy": kv["policy"],
                        "task": kv["task"],
                        "name": kv["name"],
                        "hint": kv["hint"],
                        "state": kv["state"],
                        "cpu": int(kv["cpu"]),
                        "wait": int(kv["wait"]),
                        "resp": int(kv["resp"]),
                        "tat": int(kv["tat"]),
                        "switches_in": int(kv["switches_in"]),
                        "preempts": int(kv["preempts"]),
                        "yields": int(kv["yields"]),
                        "final_q": int(kv["final_q"]),
                    }
                )
            elif kind in ("DISPATCH", "PREEMPT", "YIELD", "TERMINATE"):
                ev = {"kind": kind, **kv}
                if "tick" in ev:
                    ev["tick"] = int(ev["tick"])
                if "quantum" in ev:
                    ev["quantum"] = int(ev["quantum"])
                if "runnable" in ev:
                    ev["runnable"] = int(ev["runnable"])
                parsed["events"].append(ev)

    return parsed


def extract_timeline_segments(events: list[dict[str, Any]], exp_name: str) -> list[dict[str, Any]]:
    """Reconstructs continuous execution segments `(task, start, end, quantum, reason)`."""
    exp_events = [e for e in events if e.get("exp") == exp_name]
    segments: list[dict[str, Any]] = []
    cur_task: str | None = None
    cur_start: int = 0
    cur_q: int = 0
    cur_reason: str = ""

    for ev in exp_events:
        kind = ev["kind"]
        tick = ev["tick"]
        if kind == "DISPATCH":
            cur_task = ev["task"]
            cur_start = tick
            cur_q = ev.get("quantum", 0)
            cur_reason = ev.get("reason", "")
        elif kind in ("PREEMPT", "YIELD"):
            if cur_task is not None and tick > cur_start:
                segments.append(
                    {
                        "task": cur_task,
                        "start": cur_start,
                        "end": tick,
                        "quantum": cur_q,
                        "reason": cur_reason,
                    }
                )
            cur_task = ev["to"]
            cur_start = tick
            cur_q = ev.get("quantum", cur_q)
            cur_reason = ev.get("reason", "")
        elif kind == "TERMINATE":
            if cur_task is not None and tick >= cur_start:
                segments.append(
                    {
                        "task": cur_task,
                        "start": cur_start,
                        "end": max(tick, cur_start + 1),
                        "quantum": cur_q,
                        "reason": cur_reason,
                    }
                )
            cur_task = None

    return segments


def write_csv(path: Path, rows: list[dict[str, Any]]) -> None:
    if not rows:
        return
    with path.open("w", newline="", encoding="utf-8") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        writer.writeheader()
        writer.writerows(rows)


def generate_plots(run1: dict[str, Any], run2: dict[str, Any], out_dir: Path) -> None:
    for candidate in ("seaborn-v0_8-whitegrid", "seaborn-whitegrid", "ggplot"):
        if candidate in plt.style.available:
            plt.style.use(candidate)
            break

    # -------------------------------------------------------------------------
    # Figure 1: Static RR (TC2A) vs Dynamic Quantum RR (TC2B) Comparison
    # -------------------------------------------------------------------------
    s_stat = run1["summaries"]["TC2A_STATIC_RR"]
    s_dyn = run1["summaries"]["TC2B_DYNAMIC_RR"]

    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11.5, 4.6), dpi=150)

    metrics_labels = ["Avg Response\n(ticks)", "Avg Waiting\n(ticks)", "Avg Turnaround\n(ticks)", "Total Ticks"]
    static_vals = [s_stat["avg_resp"], s_stat["avg_wait"], s_stat["avg_tat"], s_stat["ticks"]]
    dyn_vals = [s_dyn["avg_resp"], s_dyn["avg_wait"], s_dyn["avg_tat"], s_dyn["ticks"]]

    x = np.arange(len(metrics_labels))
    w = 0.35
    b1 = ax1.bar(x - w / 2, static_vals, w, label="Static RR (Q=4)", color="#64748b")
    b2 = ax1.bar(x + w / 2, dyn_vals, w, label="Dynamic RR (2..10)", color="#2563eb")
    ax1.set_xticks(x)
    ax1.set_xticklabels(metrics_labels)
    pit_hz = run1["boot"].get("pit_hz", "50")
    tick_ms = round(1000 / int(pit_hz))
    ax1.set_ylabel(f"Ticks (1 tick = {tick_ms} ms @ {pit_hz} Hz PIT)")
    ax1.set_title("TC2: Latency & Completion (Static vs Dynamic RR)")
    ax1.legend()
    for bars in (b1, b2):
        for bar in bars:
            h = bar.get_height()
            ax1.annotate(
                f"{h:.1f}",
                xy=(bar.get_x() + bar.get_width() / 2, h),
                xytext=(0, 3),
                textcoords="offset points",
                ha="center",
                va="bottom",
                fontsize=8,
            )

    sec_labels = ["Context\nSwitches", "Preemptions", "Quantum\nAdjustments", "Jain Fairness\n(×100)"]
    sec_stat = [s_stat["switches"], s_stat["preempts"], s_stat["q_adj"], s_stat["fairness"] * 100]
    sec_dyn = [s_dyn["switches"], s_dyn["preempts"], s_dyn["q_adj"], s_dyn["fairness"] * 100]

    x2 = np.arange(len(sec_labels))
    b3 = ax2.bar(x2 - w / 2, sec_stat, w, label="Static RR (Q=4)", color="#64748b")
    b4 = ax2.bar(x2 + w / 2, sec_dyn, w, label="Dynamic RR (2..10)", color="#0ea5e9")
    ax2.set_xticks(x2)
    ax2.set_xticklabels(sec_labels)
    ax2.set_ylabel("Count / Scaled Score")
    ax2.set_title("TC2: Overhead, Adaptation & Fairness")
    ax2.legend()
    for bars in (b3, b4):
        for bar in bars:
            h = bar.get_height()
            ax2.annotate(
                f"{h:.1f}",
                xy=(bar.get_x() + bar.get_width() / 2, h),
                xytext=(0, 3),
                textcoords="offset points",
                ha="center",
                va="bottom",
                fontsize=8,
            )

    fig.suptitle("Utkarsh Micro-OS — Real Bare-Metal QEMU Measurement (Run 1)", fontsize=12, fontweight="bold")
    fig.tight_layout()
    fig.savefig(out_dir / "fig1_static_vs_dynamic_comparison.png")
    plt.close(fig)

    # -------------------------------------------------------------------------
    # Figure 2: Real Scheduling Gantt Timeline & Live Dynamic Quantum Trajectory
    # -------------------------------------------------------------------------
    segs_tc2b = extract_timeline_segments(run1["events"], "TC2B_DYNAMIC_RR")
    segs_tc4 = extract_timeline_segments(run1["events"], "TC4_STRESS_SYNC")

    fig, (ax_top, ax_mid, ax_bot) = plt.subplots(3, 1, figsize=(12, 8.2), dpi=150)
    palette = {
        "T1": "#2563eb",
        "T2": "#10b981",
        "T3": "#f59e0b",
        "T4": "#8b5cf6",
        "T5": "#ec4899",
        "T6": "#06b6d4",
    }

    task_order = ["T1", "T2", "T3", "T4"]
    y_map = {t: i for i, t in enumerate(task_order)}
    for seg in segs_tc2b:
        if seg["task"] in y_map:
            ax_top.barh(
                y_map[seg["task"]],
                seg["end"] - seg["start"],
                left=seg["start"],
                height=0.58,
                color=palette[seg["task"]],
                edgecolor="white",
                linewidth=0.6,
            )
    ax_top.set_yticks(range(len(task_order)))
    ax_top.set_yticklabels(["T1 (cpu_heavy_1)", "T2 (ui_interact)", "T3 (cpu_heavy_2)", "T4 (io_balanced)"])
    ax_top.set_xlabel(f"Scheduler Tick ({tick_ms} ms/tick @ {pit_hz} Hz PIT)")
    ax_top.set_title("TC2B Dynamic Round Robin — Real Hardware PIT Preemptive Gantt Timeline")
    ax_top.invert_yaxis()

    # Dynamic Quantum Q(t) step plot for TC2B
    q_ticks_2b = [s["start"] for s in segs_tc2b]
    q_vals_2b = [s["quantum"] for s in segs_tc2b]
    ax_mid.step(q_ticks_2b, q_vals_2b, where="post", color="#2563eb", linewidth=2.0, marker="o", markersize=4)
    ax_mid.axhline(4, color="#64748b", linestyle="--", linewidth=1.2, label="Static Baseline (Q=4)")
    ax_mid.set_ylabel("Assigned Quantum (ticks)")
    ax_mid.set_xlabel("Scheduler Tick")
    ax_mid.set_ylim(0, 11.5)
    ax_mid.set_title("TC2B Live Dynamic Quantum Evolution (Tighten under Load=4 -> Expand to Q=10 at Load=2)")
    ax_mid.legend()

    # Dynamic Quantum Q(t) step plot for TC4 (6 tasks draining to 1)
    q_ticks_4 = [s["start"] for s in segs_tc4]
    q_vals_4 = [s["quantum"] for s in segs_tc4]
    ax_bot.step(q_ticks_4, q_vals_4, where="post", color="#0f766e", linewidth=2.0, marker="s", markersize=4)
    ax_bot.axhline(4, color="#64748b", linestyle="--", linewidth=1.2, label="Base Quantum (Q=4)")
    ax_bot.set_ylabel("Assigned Quantum (ticks)")
    ax_bot.set_xlabel("Scheduler Tick")
    ax_bot.set_ylim(0, 11.5)
    ax_bot.set_title("TC4 Stress Test (6 -> 1 Tasks) — Dynamic Quantum Scaling (Q=2 -> Q=3 -> Q=4 -> Q=10)")
    ax_bot.legend()

    fig.tight_layout()
    fig.savefig(out_dir / "fig2_dynamic_quantum_timeline.png")
    plt.close(fig)

    # -------------------------------------------------------------------------
    # Figure 3: Per-Task Response Time & Turnaround Time (Static vs Dynamic)
    # -------------------------------------------------------------------------
    t_stat = [t for t in run1["tasks_final"] if t["exp"] == "TC2A_STATIC_RR"]
    t_dyn = [t for t in run1["tasks_final"] if t["exp"] == "TC2B_DYNAMIC_RR"]
    names = [f"{t['task']}\n{t['name']}" for t in t_stat]

    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11.5, 4.4), dpi=150)
    x = np.arange(len(names))
    w = 0.35

    ax1.bar(x - w / 2, [t["resp"] for t in t_stat], w, label="Static RR (Q=4)", color="#64748b")
    ax1.bar(x + w / 2, [t["resp"] for t in t_dyn], w, label="Dynamic RR", color="#10b981")
    ax1.set_xticks(x)
    ax1.set_xticklabels(names, fontsize=8.5)
    ax1.set_ylabel("Response Time (ticks)")
    ax1.set_title("Per-Task Response Time (Lower is Better)")
    ax1.legend()

    ax2.bar(x - w / 2, [t["tat"] for t in t_stat], w, label="Static RR (Q=4)", color="#64748b")
    ax2.bar(x + w / 2, [t["tat"] for t in t_dyn], w, label="Dynamic RR", color="#2563eb")
    ax2.set_xticks(x)
    ax2.set_xticklabels(names, fontsize=8.5)
    ax2.set_ylabel("Turnaround Time (ticks)")
    ax2.set_title("Per-Task Turnaround Time (Lower is Better)")
    ax2.legend()

    fig.suptitle("Per-Task Performance Breakdown — TC2A vs TC2B (Real QEMU Logs)", fontsize=12, fontweight="bold")
    fig.tight_layout()
    fig.savefig(out_dir / "fig3_per_task_breakdown.png")
    plt.close(fig)

    # -------------------------------------------------------------------------
    # Figure 4: TC6 Repeatability (Run 1 vs Run 2) & TC3 Boundary Overhead
    # -------------------------------------------------------------------------
    exps = ["TC1_MIN_2TASK", "TC2A_STATIC_RR", "TC2B_DYNAMIC_RR", "TC3_BOUNDARY_Q1", "TC4_STRESS_SYNC"]
    short_labels = ["TC1\n(2T Q=4)", "TC2A\n(4T Static)", "TC2B\n(4T Dyn)", "TC3\n(2T Q=1)", "TC4\n(6T Stress)"]

    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11.5, 4.4), dpi=150)
    x = np.arange(len(exps))
    w = 0.35

    r1_ticks = [run1["summaries"][e]["ticks"] for e in exps]
    r2_ticks = [run2["summaries"][e]["ticks"] for e in exps]
    ax1.bar(x - w / 2, r1_ticks, w, label="QEMU Boot Run 1", color="#2563eb")
    ax1.bar(x + w / 2, r2_ticks, w, label="QEMU Boot Run 2", color="#f59e0b")
    ax1.set_xticks(x)
    ax1.set_xticklabels(short_labels, fontsize=8.5)
    ax1.set_ylabel("Total Ticks")
    ax1.set_title("TC6 Repeatability — Total Execution Ticks (Run 1 vs Run 2)")
    ax1.legend()

    r1_sw = [run1["summaries"][e]["switches"] for e in exps]
    r2_sw = [run2["summaries"][e]["switches"] for e in exps]
    ax2.bar(x - w / 2, r1_sw, w, label="QEMU Boot Run 1", color="#0ea5e9")
    ax2.bar(x + w / 2, r2_sw, w, label="QEMU Boot Run 2", color="#f97316")
    ax2.set_xticks(x)
    ax2.set_xticklabels(short_labels, fontsize=8.5)
    ax2.set_ylabel("Context Switches")
    ax2.set_title("TC6 Repeatability & TC3 Q=1 Switching Overhead Contrast")
    ax2.legend()

    fig.suptitle("Utkarsh Micro-OS — Repeatability Verification & Boundary Overhead", fontsize=12, fontweight="bold")
    fig.tight_layout()
    fig.savefig(out_dir / "fig4_repeatability_and_boundary.png")
    plt.close(fig)


def main() -> int:
    project_root = Path(__file__).resolve().parent.parent
    run1_path = project_root / "traces" / "qemu_boot_run1.log"
    run2_path = project_root / "traces" / "qemu_boot_run2.log"
    results_dir = project_root / "results"
    results_dir.mkdir(parents=True, exist_ok=True)

    run1 = parse_trace_file(run1_path)
    run2 = parse_trace_file(run2_path)

    if run1["suite_status"] != "PASS" or run2["suite_status"] != "PASS":
        print(
            f"[analyze_traces] ERROR: Suite did not pass (run1={run1['suite_status']}, run2={run2['suite_status']})",
            file=sys.stderr,
        )
        return 1

    # Write CSVs for Run 1
    summary_rows = list(run1["summaries"].values())
    write_csv(results_dir / "experiment_summaries_run1.csv", summary_rows)
    write_csv(results_dir / "experiment_summaries_run2.csv", list(run2["summaries"].values()))
    write_csv(results_dir / "task_metrics_run1.csv", run1["tasks_final"])

    # Compute TC6 repeatability comparison
    repeatability = {}
    for exp, s1 in run1["summaries"].items():
        s2 = run2["summaries"].get(exp, {})
        repeatability[exp] = {
            "run1_ticks": s1["ticks"],
            "run2_ticks": s2.get("ticks"),
            "tick_delta": abs(s1["ticks"] - s2.get("ticks", 0)),
            "run1_switches": s1["switches"],
            "run2_switches": s2.get("switches"),
            "switch_delta": abs(s1["switches"] - s2.get("switches", 0)),
            "run1_fairness": s1["fairness"],
            "run2_fairness": s2.get("fairness"),
            "completed_match": s1["completed"] == s2.get("completed"),
        }

    report_json = {
        "boot": run1["boot"],
        "timer_final_run1": run1["timer_final"],
        "timer_final_run2": run2["timer_final"],
        "sync_results_run1": run1["sync_results"],
        "mem_stats_run1": run1["mem_stats"],
        "summaries_run1": run1["summaries"],
        "summaries_run2": run2["summaries"],
        "repeatability_tc6": repeatability,
    }
    (results_dir / "analysis_report.json").write_text(
        json.dumps(report_json, indent=2), encoding="utf-8"
    )

    generate_plots(run1, run2, results_dir)

    print("[analyze_traces] Parsed genuine QEMU traces successfully.")
    print(json.dumps(report_json["repeatability_tc6"], indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
