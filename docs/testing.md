# Utkarsh Micro-OS — Testing Strategy & Verification Evidence

## 1. Strict Distinction Between Test Layers

Following CA-6 Section 15 and project verification rules, **Utkarsh Micro-OS** separates testing into three distinct, non-overlapping layers:

| Layer | Execution Target | What It Validates | How to Run |
|---|---|---|---|
| **Layer A — Host-Side Rust Unit & Mechanism Tests** | Ubuntu 22.04 WSL (`x86_64-unknown-linux-gnu`) | Pure logic, state machines, FIFO wrap-around, dynamic quantum equations, PIT divisor math, multi-threaded `SpinLock` contention, `BumpAllocator` bounds/OOM/reclamation. | `cargo test` |
| **Layer B — Bare-Metal QEMU Kernel Integration Tests (TC1–TC6)** | Real `x86_64-unknown-none` ELF64 kernel booted via Limine in QEMU (BIOS & UEFI) | Real Limine boot, HHDM memory map, GDT/TSS/IDT, `#BP` exception, 8259A PIC, 50 Hz 8254 PIT hardware `IRQ0`, real x86_64 stack context switches, `IrqSpinLock` under live preemption, dynamic quantum adaptation, OOM/invalid-op resilience, and Run 1 vs Run 2 repeatability. | `./scripts/run_all_tests.sh` |
| **Layer C — Companion Simulator Tests (HF Space)** | Python 3 (`pytest`) inside `hf-space/` | Verifies the educational Gradio companion simulator mirrors the kernel's dynamic quantum rules cleanly (explicitly NOT a kernel test). | `cd hf-space && python3 -m pytest -v` |

---

## 2. Host-Side Rust Test Suite (`30 / 30` PASSED)

Executed via `cargo test` (full verbatim output saved in [`results/host_cargo_test.log`](../results/host_cargo_test.log)):

| Test File | Tests | Scope Verified | Status |
|---|---:|---|---|
| `tests/task_tests.rs` | 6 | TCB creation, empty-name rejection, valid & invalid state transitions, EWMA/response/turnaround math, SysV 16-byte stack alignment (`rsp % 16 == 8`). | **PASS (6/6)** |
| `tests/ready_queue_tests.rs` | 4 | Strict FIFO ordering, 10-round circular wrap-around, full & duplicate rejection, mid-queue removal preserving order. | **PASS (4/4)** |
| `tests/scheduler_tests.rs` | 3 | 2-task Static RR alternation & `1.000` fairness, cooperative yield & block/unblock lifecycle, termination queue draining. | **PASS (3/3)** |
| `tests/dynamic_quantum_tests.rs` | 5 | High-load tightening, low-load CPU-bound streak expansion, interactive burst fit, min/max clamping, comparative Dynamic vs Static switch reduction on 2-task CPU workload. | **PASS (5/5)** |
| `tests/timer_tests.rs` | 3 | PIT divisor math (`100 Hz`, `19 Hz`, `1000 Hz`), `0 Hz` and out-of-range rejection, `TickClock` monotonic ticks & ms conversion. | **PASS (3/3)** |
| `tests/sync_tests.rs` | 3 | `SpinLock` `try_lock`/drop semantics, 4-thread × 5,000-iteration zero-lost-update contention test, `IrqSpinLock` 4-thread stress test. | **PASS (3/3)** |
| `tests/memory_tests.rs` | 3 | `align_up` rounding/overflow rejection, aligned multi-block bump allocation & automatic arena reset on zero active, uninitialized/zero-size/bad-align/OOM rejection. | **PASS (3/3)** |
| `tests/boundary_and_invalid_tests.rs` | 3 | `Q = 1` every-tick preemption boundary, invalid static/dynamic configs & empty-CPU ops & full task table rejection, invalid heap region init rejection. | **PASS (3/3)** |
| **Total** | **30** | All host-side unit & mechanism suites | **30 / 30 PASS** |

---

## 3. Bare-Metal QEMU Integration Test Matrix (CA-6 TC1–TC6)

All six required CA-6 test cases execute inside the real bare-metal Limine kernel on `qemu-system-x86_64` (`-M q35 -m 128M`). On pass, the kernel signals `QemuExitCode::Success` (`0x10` -> QEMU exit status `33`).

| Test Case | Configuration & Workload | Pass Criteria | Real Run 1 Evidence (`traces/qemu_boot_run1.log`) | Status |
|---|---|---|---|---|
| **Boot & HW** | Limine BIOS + UEFI OVMF boot, COM1, FB, GDT/TSS, IDT, `#BP`, PIC, 50 Hz PIT | Base revision OK, `#BP` handled, live `IRQ0` ticks > 0, `512 KiB` heap in Limine RAM | `124 MiB` usable RAM, `HHDM=0xffff800000000000`, `1024x768@32bpp`, `divisor=23863`, live ticks verified | **PASS** |
| **TC1** Minimum Config | 2 CPU-bound tasks (`worker_alpha`, `worker_beta`, 12 CPU ticks each), Static RR `Q=4` | Both terminate, `>=2` preemptions, `24` work units completed | `ticks=26, switches=8, preempts=6, avg_wait=12.5, avg_tat=25.5, fairness=1.000` | **PASS** |
| **TC2A** Multi-Task Baseline | 4 mixed tasks (`cpu_heavy_1`, `ui_interact`, `cpu_heavy_2`, `io_balanced`), Static RR `Q=4` | All 4 complete, preemptions `>=4`, voluntary yields `>=6` | `ticks=80, switches=28, preempts=14, yields=10, avg_resp=5.0, avg_tat=72.2, fairness=0.977` | **PASS** |
| **TC2B** Specialization | Identical 4 mixed tasks under Dynamic RR (`min=2, base=4, max=10`) | All 4 complete, `q_adj >= 1`, real quantum transitions observed | `ticks=74, switches=31, q_adj=9, avg_resp=4.0 (-20%), avg_tat=69.0, fairness=0.965` | **PASS** |
| **TC3** Boundary Case | 2 tasks at minimum quantum `Q=1`, PIT min/max (`19 Hz`/`1000 Hz`), full `ReadyQueue<2>` rejection | Both complete under every-tick preemption + all boundary assertions pass | `ticks=44, switches=46, preempts=44, fairness=0.968, pit_min/max=ok, full_q=Err(Full)` | **PASS** |
| **TC4A / TC4B** Race -> Sync + Heap | TC4A: 2 tasks × 3 unsynchronized RMW (`expected=6`); TC4B: 6 tasks × 200 `IrqSpinLock` increments (`expected=1200`), Dynamic RR | TC4A reproduces lost updates (`observed < 6`); TC4B completes with `observed == 1200`, `0` valid heap failures | TC4A `observed=3/6` (`3` lost); TC4B `ticks=61, switches=32, q_adj=11, counter=1200/1200, heap=98304B/524288B` | **PASS** |
| **TC5** Failure / Invalid Ops | `Terminated->Ready`, duplicate ready-queue enqueue, inverted `DynamicQuantumConfig`, `0 Hz`/`5000 Hz` PIT, zero-size/bad-align/OOM `BumpAllocator` + reclamation | Every invalid operation cleanly returns `Err(...)` without kernel panic | `invalid_state=true, dup_q=true, bad_qcfg=true, bad_pit=true, alloc_err=true, reclaim=true` | **PASS** |
| **TC6** Repeatability | Two independent QEMU boots (`qemu_boot_run1.log` vs `qemu_boot_run2.log`) parsed by `analyze_traces.py` | Both boots exit `33` (`PASS`), `completed_match=true` on all experiments, bounded hardware-timer jitter | TC1 `Δ=0 ticks, Δ=0 switches`; TC2A `Δ=7`; TC2B `Δ=3`; TC3 `Δ=1`; TC4 `Δ=8`; all `completed_match=true` | **PASS** |

---

## 4. Captured Raw Evidence Files

- **Host Rust Test Log:** `results/host_cargo_test.log`
- **QEMU Run 1 Serial Log (BIOS):** `traces/qemu_boot_run1.log`
- **QEMU Run 2 Serial Log (BIOS Repeatability):** `traces/qemu_boot_run2.log`
- **QEMU UEFI OVMF Boot Log:** `traces/qemu_uefi_boot.log`
- **Parsed Experiment Summaries:** `results/experiment_summaries_run1.csv`, `results/experiment_summaries_run2.csv`, `results/analysis_report.json`
- **Per-Task Final Metrics:** `results/task_metrics_run1.csv`
- **Generated Data Plots:** `results/fig1_static_vs_dynamic_comparison.png`, `results/fig2_dynamic_quantum_timeline.png`, `results/fig3_per_task_breakdown.png`, `results/fig4_repeatability_and_boundary.png`
