# Utkarsh Micro-OS (CA-6 — Rust Micro-OS Engineering Project)

An educational, bare-metal **x86_64 Rust Micro-OS** booted via **Limine** and executed in **QEMU**, implementing core operating-system mechanisms from scratch with a **Scheduler Engineering Specialization: Round Robin with Dynamic Time Quantum**.

> **Project Metadata**
> - **Project Name:** Utkarsh Micro-OS
> - **Course Assessment:** Operating Systems — CA-6 (Individual Project)
> - **Target Architecture:** `x86_64` (`x86_64-unknown-none`, `#![no_std]`, `#![no_main]`)
> - **Bootloader:** Limine v8.x (Hybrid BIOS + UEFI ISO)
> - **Emulator:** QEMU (`qemu-system-x86_64`)
> - **Development Environment:** Ubuntu 22.04 WSL + VS Code
> - **Specialization:** Minimal Round Robin Micro-OS with Load- & Behavior-Adaptive Dynamic Time Quantum
> - **GitHub Repository:** https://github.com/lnutkarsh56-sudo/utkarshv-micro-os
> - **Live Hugging Face Space (Scheduler Simulator Companion):** https://huggingface.co/spaces/Lnutkarsh56/utkarsh

---

## Implemented OS Mechanisms (100% Bare-Metal Kernel)

1. **Limine Higher-Half Boot (`src/main.rs`, `linker.ld`, `limine.conf`):** Boots directly into 64-bit Long Mode at `0xffffffff80000000`, validates Limine Base Revision, discovers usable physical RAM via Limine's Memory Map + HHDM, and initializes the kernel framebuffer.
2. **Kernel Console & Structured Diagnostics (`src/drivers/serial.rs`, `src/drivers/framebuffer.rs`, `src/kernel/log.rs`):** Dual-output 16550A COM1 UART (`0x3F8`, 16-byte hardware TX FIFO) and Limine 32-bpp linear framebuffer text console (8×8 bitmap font), plus structured `[TICK=...][LEVEL][SUBSYS]` logs and machine-parseable `TRACE|...` records.
3. **x86_64 CPU Protection & Interrupts (`src/kernel/gdt.rs`, `src/kernel/idt.rs`, `src/drivers/pic.rs`):** Custom 64-bit GDT + TSS with a dedicated 16 KiB IST1 Double Fault (`#DF`) stack, 256-entry IDT with exception handlers (`#DE`, `#BP`, `#UD`, `#DF`, `#GP`, `#PF`), and dual 8259A PIC remapping (`IRQ0..15 -> vectors 32..47`).
4. **Hardware Timer (`src/timer/pit.rs`, `src/timer/clock.rs`):** Real Intel 8253/8254 PIT Channel 0 programmed in Mode 3 Square Wave at 50 Hz (20 ms/tick, divisor `23863`), driving asynchronous hardware `IRQ0` preemption and a lock-free monotonic `TickClock`.
5. **Task Management & Real Context Switching (`src/task/tcb.rs`, `src/task/context.rs`):** `TaskId`, validated 5-state lifecycle (`New`, `Ready`, `Running`, `Blocked`, `Terminated`), per-task 16 KiB kernel stacks allocated from the kernel heap, and naked x86_64 `switch_context` assembly preserving all callee-saved registers (`r15..r12, rbx, rbp, rsp`) alongside `irq0_timer_stub`'s caller-saved frame.
6. **Circular FIFO Ready Queue (`src/scheduler/ready_queue.rs`):** Fixed-capacity `no_std` circular ring buffer with explicit duplicate, full, and empty error handling.
7. **Round Robin + Dynamic Time Quantum Specialization (`src/scheduler/engine.rs`, `src/scheduler/dynamic_quantum.rs`):** Supports both baseline Static Round Robin and Load- & Behavior-Adaptive Dynamic Quantum (`min=2, base=4, max=10` ticks) using integer fixed-point EWMA burst tracking (`ewma_burst_x10`) and ready-queue load thresholds (`HIGH_LOAD_TIGHTEN`, `INTERACTIVE_BURST_FIT`, `BALANCED_BASE`, `LOW_LOAD_CPU_EXPAND`).
8. **Synchronization (`src/sync/spinlock.rs`):** Atomic test-and-set `SpinLock<T>` with contention telemetry and interrupt-safe `IrqSpinLock<T>` (`pushfq; pop; cli` / `sti`) preventing single-core IRQ deadlocks.
9. **Memory Management (`src/memory/bump.rs`):** Alignment-aware `BumpAllocator` operating over 512 KiB of real physical RAM discovered from Limine's memory map (`phys=0x100000`, `HHDM=0xffff800000100000`), with overflow-safe bounds checks, OOM rejection, and automatic arena reclamation on zero active allocations.
10. **Python Trace Analysis & Hugging Face Simulator (`scripts/analyze_traces.py`, `hf-space/`):** Automated trace parser + Matplotlib plot generator for genuine QEMU logs, plus a clearly labelled Gradio scheduler simulator companion app.

---

## Repository Structure

```text
utkarsh-micro-os-ca6/
├── .cargo/config.toml         # x86_64-unknown-none kernel code-model & linker flags
├── Cargo.toml                 # Crate manifest (lib + kernel binary with `kernel` feature)
├── linker.ld                  # Higher-half ELF64 linker script for Limine
├── limine.conf                # Limine v8.x boot menu configuration
├── src/
│   ├── lib.rs                 # Shared `#![no_std]` kernel library (bare-metal + host tests)
│   ├── main.rs                # `#![no_std]` `#![no_main]` Limine `_start` entry point
│   ├── kernel/                # arch.rs, gdt.rs, idt.rs, log.rs, runtime.rs, demo.rs
│   ├── task/                  # tcb.rs, context.rs (x86_64 switch_context)
│   ├── scheduler/             # ready_queue.rs, dynamic_quantum.rs, engine.rs
│   ├── timer/                 # pit.rs (8254 PIT), clock.rs (monotonic TickClock)
│   ├── sync/                  # spinlock.rs (SpinLock + IrqSpinLock)
│   ├── memory/                # bump.rs (BumpAllocator + KernelAllocator)
│   └── drivers/               # serial.rs (COM1), pic.rs (8259A), framebuffer.rs, qemu_exit.rs
├── tests/                     # 30 host-side Rust unit & mechanism tests (8 test files)
├── scripts/                   # fetch_limine.sh, build_iso.sh, run_qemu.sh, run_all_tests.sh, analyze_traces.py
├── traces/                    # Real COM1 logs captured from QEMU BIOS & UEFI boots
├── results/                   # Parsed CSV/JSON metrics, host test logs & Matplotlib plots
├── screenshots/               # Real QEMU 1024x768 Limine framebuffer boot screenshot
├── docs/                      # Architecture, Design, Testing, Debugging, Performance, Limitations, Report, Viva Q&A
├── desktop-ui/                # Aurora Workstation Modern Desktop Companion UI (Python bridge + live QEMU/cargo + 5 arcade games)
├── hf-space/                  # Hugging Face Space companion (Gradio SDK scheduler simulator)
├── hf-space-static/           # Hugging Face Space companion (Static HTML/JS SDK scheduler simulator)
├── Launch-MicroOS-Desktop.ps1 # 1-click PowerShell launcher for Aurora Workstation Desktop + File Explorer
├── Launch-MicroOS-Desktop.bat # 1-click Windows launcher for Aurora Workstation Desktop
└── Launch-Utkarsh-Micro-OS.bat # 1-click Windows launcher for raw QEMU Limine framebuffer window
```

---

## Prerequisites (Ubuntu 22.04 WSL)

```bash
# System tools
sudo apt update
sudo apt install -y build-essential git curl xorriso qemu-system-x86 ovmf python3 python3-matplotlib python3-numpy python3-pandas python3-pytest

# Rust bare-metal target
rustup target add x86_64-unknown-none
```

---

## Build, Run & Test Instructions

### 1. Run the Complete Automated Verification Pipeline
Runs all **30 host-side Rust tests**, builds the bare-metal ELF64 kernel and hybrid Limine ISO, executes **two independent QEMU boots** (TC1–TC5 + TC6 repeatability), parses traces, and regenerates all plots in `results/`:

```bash
./scripts/run_all_tests.sh
```

### 2. Run Host-Side Rust Unit & Mechanism Tests Only
```bash
cargo test
```

### 3. Build the Bootable Limine Hybrid ISO Only
```bash
./scripts/fetch_limine.sh   # First time only (clones Limine v8.x-binary)
./scripts/build_iso.sh      # Compiles x86_64-unknown-none kernel & creates utkarsh-micro-os.iso
```

### 4. Boot Utkarsh Micro-OS in QEMU
```bash
# Headless BIOS boot (captures COM1 trace to traces/qemu_boot.log; exits with code 33 on PASS)
./scripts/run_qemu.sh headless traces/qemu_boot.log 30

# Headless UEFI boot using OVMF firmware
./scripts/run_qemu.sh uefi traces/qemu_uefi_boot.log 30

# Graphical QEMU window (displays Limine framebuffer console + writes COM1 to log)
./scripts/run_qemu.sh gui traces/qemu_gui.log
```

### 5. Re-Run Python Trace Analysis & Plot Generation
```bash
python3 scripts/analyze_traces.py
```

---

## Verified Real QEMU Execution Summary (50 Hz PIT, Latest Clean-Build Run 1)

| Test Case | Policy | Tasks Completed | Total Ticks | Switches | Q-Adj | Avg Resp (ticks) | Avg Wait (ticks) | Avg TAT (ticks) | Jain Fairness | Result |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| **TC1** Minimum 2-Task | Static RR (Q=4) | 2 / 2 | 26 | 8 | 0 | 2.0 | 12.5 | 25.5 | 1.000 | **PASS** |
| **TC2A** Mixed 4-Task Baseline | Static RR (Q=4) | 4 / 4 | 80 | 28 | 0 | 5.0 | 52.2 | 72.2 | 0.977 | **PASS** |
| **TC2B** Mixed 4-Task Specialization | Dynamic RR (2..10) | 4 / 4 | 74 | 31 | 9 | **4.0** (-20%) | **50.5** | **69.0** | 0.965 | **PASS** |
| **TC3** Boundary Q=1 | Static RR (Q=1) | 2 / 2 | 44 | 46 | 0 | 0.5 | 18.5 | 40.5 | 0.968 | **PASS** |
| **TC4A** Unsynchronized Race Demo | Static RR (Q=2) | 2 / 2 | — | — | 0 | — | — | — | `observed=3/6` (`3` lost) | **PASS** |
| **TC4B** 6-Task Stress + `IrqSpinLock` | Dynamic RR (2..10) | 6 / 6 | 61 | 32 | 11 | 5.0 | 46.3 | 56.5 | 0.982 | **PASS** |
| **TC5** Invalid Ops & OOM | Kernel Checks | — | — | — | — | — | — | — | — | **PASS** |

- **Synchronization Proof (Problem → Fix):** `TC4A` visibly loses `3 / 6` updates without a lock (`observed=3`), whereas `TC4B` preserves `1200 / 1200` increments under `IrqSpinLock` (`0` lost updates).
- **Kernel Heap (`BumpAllocator`):** `512 KiB` arena in Limine usable RAM; peak usage `98,304 B` (`6 × 16 KiB` task stacks), `0` failed allocations during valid execution, clean `OutOfMemory` rejection in TC5.
- **Host-Side Unit & Mechanism Tests:** `30 / 30` passed (`results/host_cargo_test.log`), plus `0` warnings under `cargo clippy -- -D warnings` on both host and bare-metal targets.
- **Real QEMU Boot Screenshot:** [`screenshots/qemu_boot_framebuffer.png`](screenshots/qemu_boot_framebuffer.png) (captured directly from Limine's `1024×768@32bpp` framebuffer via QEMU monitor `screendump`).

---

## Documentation Index

- [Architecture & Data/Control Flow Diagram](docs/architecture.md)
- [Detailed Design Decisions & `unsafe` Policy](docs/design.md)
- [Testing Strategy & Verification Evidence](docs/testing.md)
- [Kernel Debugging Log](docs/debugging-log.md)
- [Performance Analysis & Plots](docs/performance-analysis.md)
- [System Limitations](docs/limitations.md)
- [Complete CA-6 Technical Report](docs/technical-report.md)
- [Individual Viva Questions & Answers](docs/viva-qa.md)

---

## Companion Hugging Face Space (Scheduler Simulator) & Aurora Desktop UI

- **Live Hugging Face Space:** [https://huggingface.co/spaces/Lnutkarsh56/utkarsh](https://huggingface.co/spaces/Lnutkarsh56/utkarsh)
- **`hf-space-static/` (Static HTML/JS SDK)** and **`hf-space/` (Gradio SDK):** Interactive web visualizers for exploring multi-task Round Robin & Dynamic Time Quantum scheduling (ready queue, Gantt timeline, live $Q(t)$ curve, waiting time, turnaround time, and context switches).
- **`desktop-ui/` (Aurora Workstation Companion UI):** Local Windows/Python bridge (`Launch-MicroOS-Desktop.ps1` / `Launch-MicroOS-Desktop.bat`) with 4 switchable themes, Developer Terminal (`who am i`, `ping`, `scan wifi`, `snap store`, `dmesg`, `sched`, `run-qemu`, `run-tests`), File System, real kernel diagnostics, and 5 playable arcade games.

> **Important Academic Note:** Both the Hugging Face Space (`hf-space/` / `hf-space-static/`) and the Aurora Desktop UI (`desktop-ui/`) are explicitly labelled as **companion visualization/control interfaces** — **not** the bare-metal x86_64 Rust kernel itself, which compiles to `x86_64-unknown-none` and boots via Limine inside QEMU.
