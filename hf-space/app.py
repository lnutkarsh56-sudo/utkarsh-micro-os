"""
Utkarsh Micro-OS — Interactive Hugging Face Space Companion (Gradio).

Clearly labelled as an educational scheduler simulator mirroring Utkarsh Micro-OS's
Round Robin + Dynamic Time Quantum policy (NOT the actual bare-metal x86_64 kernel).
"""

from __future__ import annotations

import gradio as gr
import pandas as pd

from simulator import DynamicConfig, TaskSpec, render_comparison_figure, run_simulation

PRESETS = {
    "CA-6 TC2 Mixed Workload (4 Tasks)": [
        ["cpu_heavy_1", 0, 20, 0],
        ["ui_interact", 0, 6, 1],
        ["cpu_heavy_2", 0, 20, 0],
        ["io_balanced", 0, 12, 3],
    ],
    "Low-Load CPU-Bound (2 Tasks — Expansion Demo)": [
        ["worker_alpha", 0, 24, 0],
        ["worker_beta", 0, 24, 0],
    ],
    "High-Load Contention (6 Tasks — Tightening Demo)": [
        ["sync_t1", 0, 10, 0],
        ["sync_t2", 0, 10, 0],
        ["sync_t3", 0, 10, 0],
        ["sync_t4", 0, 10, 0],
        ["sync_t5", 0, 10, 0],
        ["sync_t6", 0, 10, 0],
    ],
    "Staggered Arrivals (Mixed)": [
        ["batch_job", 0, 18, 0],
        ["sensor_poll", 2, 5, 1],
        ["logger", 4, 9, 3],
        ["compute_node", 6, 16, 0],
    ],
}


def load_preset(preset_name: str):
    return PRESETS.get(preset_name, PRESETS["CA-6 TC2 Mixed Workload (4 Tasks)"])


def simulate_ui(
    task_table,
    static_quantum: int,
    min_q: int,
    base_q: int,
    max_q: int,
    low_thresh: int,
    high_thresh: int,
):
    rows = task_table.values.tolist() if isinstance(task_table, pd.DataFrame) else task_table
    specs: list[TaskSpec] = []
    for row in rows:
        if not row or len(row) < 4:
            continue
        name = str(row[0]).strip()
        if not name:
            continue
        specs.append(
            TaskSpec(
                name=name,
                arrival=int(float(row[1])),
                burst=max(1, int(float(row[2]))),
                yield_every=max(0, int(float(row[3]))),
            )
        )

    if not specs:
        raise gr.Error("Please enter at least one valid task in the table.")

    cfg = DynamicConfig(
        min_quantum=int(min_q),
        base_quantum=int(base_q),
        max_quantum=int(max_q),
        low_load_threshold=int(low_thresh),
        high_load_threshold=int(high_thresh),
    )
    try:
        cfg.validate()
    except ValueError as exc:
        raise gr.Error(str(exc)) from exc

    static_res = run_simulation(specs, mode="static", static_quantum=int(static_quantum), dyn_cfg=cfg)
    dynamic_res = run_simulation(specs, mode="dynamic", static_quantum=int(static_quantum), dyn_cfg=cfg)

    fig = render_comparison_figure(static_res, dynamic_res)

    comparison_df = pd.DataFrame(
        [
            {
                "Policy": f"Static Round Robin (Q={int(static_quantum)})",
                "Total Ticks": static_res["total_ticks"],
                "Context Switches": static_res["context_switches"],
                "Quantum Adjustments": static_res["quantum_adjustments"],
                "Avg Waiting Time": static_res["avg_wait"],
                "Avg Response Time": static_res["avg_response"],
                "Avg Turnaround Time": static_res["avg_turnaround"],
                "Jain's Fairness": static_res["fairness"],
            },
            {
                "Policy": f"Dynamic Quantum RR ({min_q}..{max_q})",
                "Total Ticks": dynamic_res["total_ticks"],
                "Context Switches": dynamic_res["context_switches"],
                "Quantum Adjustments": dynamic_res["quantum_adjustments"],
                "Avg Waiting Time": dynamic_res["avg_wait"],
                "Avg Response Time": dynamic_res["avg_response"],
                "Avg Turnaround Time": dynamic_res["avg_turnaround"],
                "Jain's Fairness": dynamic_res["fairness"],
            },
        ]
    )

    per_task_dyn_df = pd.DataFrame(dynamic_res["per_task"])
    trace_df = pd.DataFrame(dynamic_res["trace"])

    return fig, comparison_df, per_task_dyn_df, trace_df


with gr.Blocks(title="Utkarsh Micro-OS — Scheduler Simulator", theme=gr.themes.Soft()) as demo:
    gr.Markdown(
        """
# ⚙️ Utkarsh Micro-OS — Round Robin & Dynamic Quantum Visualizer
> **SIMULATOR DISCLAIMER:** This interactive web app is an **educational Python scheduler simulator** built as a companion to **Utkarsh Micro-OS (CA-6)**. It implements the exact same scheduling equations as the bare-metal Rust kernel (`src/scheduler/`), **but it is NOT the actual bare-metal x86_64 kernel** (which boots via Limine inside QEMU).
        """
    )

    with gr.Row():
        preset = gr.Dropdown(
            choices=list(PRESETS.keys()),
            value="CA-6 TC2 Mixed Workload (4 Tasks)",
            label="Workload Preset",
        )
        run_btn = gr.Button("▶ Run Static vs Dynamic Simulation", variant="primary")

    task_df = gr.Dataframe(
        headers=["Task Name", "Arrival Tick", "CPU Burst (ticks)", "Yield Every N Ticks (0 = CPU-bound)"],
        datatype=["str", "number", "number", "number"],
        value=PRESETS["CA-6 TC2 Mixed Workload (4 Tasks)"],
        row_count=(1, "dynamic"),
        col_count=(4, "fixed"),
        label="Task Workload Definition",
    )

    with gr.Row():
        static_q = gr.Slider(1, 12, value=4, step=1, label="Static RR Quantum (ticks)")
        min_q = gr.Slider(1, 6, value=2, step=1, label="Dynamic Min Quantum")
        base_q = gr.Slider(2, 10, value=4, step=1, label="Dynamic Base Quantum")
        max_q = gr.Slider(4, 16, value=10, step=1, label="Dynamic Max Quantum")
        low_t = gr.Slider(1, 4, value=2, step=1, label="Low-Load Expand Threshold")
        high_t = gr.Slider(2, 8, value=4, step=1, label="High-Load Tighten Threshold")

    timeline_plot = gr.Plot(label="Scheduling Timeline, Dynamic Quantum & Ready-Queue Load")
    summary_table = gr.Dataframe(label="Static RR vs Dynamic Quantum RR — Aggregate Metrics")

    with gr.Row():
        task_metrics_table = gr.Dataframe(label="Dynamic RR — Per-Task Waiting / Response / Turnaround Metrics")
    trace_table = gr.Dataframe(label="Step-by-Step Ready Queue & Quantum Decision Trace (Dynamic RR)")

    preset.change(fn=load_preset, inputs=preset, outputs=task_df)
    run_btn.click(
        fn=simulate_ui,
        inputs=[task_df, static_q, min_q, base_q, max_q, low_t, high_t],
        outputs=[timeline_plot, summary_table, task_metrics_table, trace_table],
    )
    demo.load(
        fn=simulate_ui,
        inputs=[task_df, static_q, min_q, base_q, max_q, low_t, high_t],
        outputs=[timeline_plot, summary_table, task_metrics_table, trace_table],
    )

if __name__ == "__main__":
    demo.launch()
