"""Unit tests for the Hugging Face Space companion scheduler simulator."""

from simulator import DynamicConfig, TaskSpec, render_comparison_figure, run_simulation


def test_mixed_workload_static_vs_dynamic():
    specs = [
        TaskSpec("cpu_heavy_1", 0, 20, 0),
        TaskSpec("ui_interact", 0, 6, 1),
        TaskSpec("cpu_heavy_2", 0, 20, 0),
        TaskSpec("io_balanced", 0, 12, 3),
    ]
    cfg = DynamicConfig(min_quantum=2, base_quantum=4, max_quantum=10, high_load_threshold=4, low_load_threshold=2)
    static_res = run_simulation(specs, mode="static", static_quantum=4, dyn_cfg=cfg)
    dyn_res = run_simulation(specs, mode="dynamic", static_quantum=4, dyn_cfg=cfg)

    assert static_res["total_ticks"] == 58
    assert dyn_res["total_ticks"] == 58
    assert dyn_res["quantum_adjustments"] > 0
    assert dyn_res["avg_response"] <= static_res["avg_response"]

    fig = render_comparison_figure(static_res, dyn_res)
    assert fig is not None


def test_low_load_cpu_bound_expansion_cuts_switches():
    specs = [
        TaskSpec("worker_a", 0, 24, 0),
        TaskSpec("worker_b", 0, 24, 0),
    ]
    static_res = run_simulation(specs, mode="static", static_quantum=4)
    dyn_res = run_simulation(specs, mode="dynamic", static_quantum=4)
    assert dyn_res["context_switches"] < static_res["context_switches"]
