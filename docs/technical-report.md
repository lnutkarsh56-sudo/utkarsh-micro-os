# CA-6 Technical Report: Utkarsh Micro-OS — An Educational Bare-Metal x86_64 Rust Micro-OS with Dynamic Time Quantum Round Robin Scheduling

**Course:** Operating Systems (Continuous Assessment — CA-6, 15 Marks)  
**Author:** Utkarsh (Individual Engineering Project)  
**Target Platform:** x86_64 (`x86_64-unknown-none`) | **Bootloader:** Limine v8.x (BIOS + UEFI) | **Emulator:** QEMU 6.2.0  
**Language:** Rust (`#![no_std]`, `#![no_main]`) + Python 3 (Trace Analysis & Companion Simulator)  
**Specialization Track:** Track A — Scheduler Engineering (*Minimal Round Robin Micro-OS with Dynamic Quantum*)  
**GitHub Repository:** https://github.com/lnutkarsh56-sudo/utkarshv-micro-os  
**Live Hugging Face Space (Companion Simulator):** https://huggingface.co/spaces/Lnutkarsh56/utkarsh  

---

## 1. Abstract

This report presents the design, bare-metal implementation, verification, and quantitative evaluation of **Utkarsh Micro-OS**, an educational x86_64 operating-system kernel written in Rust (`#![no_std]`, `#![no_main]`), booted via the Limine v8.x bootloader, and validated in QEMU under both Legacy BIOS and UEFI (OVMF) firmware. Rather than simulating operating-system abstractions in userspace, Utkarsh Micro-OS constructs a real higher-half 64-bit kernel incorporating a custom GDT and 64-bit TSS (with IST1 Double Fault protection), a 256-entry IDT, dual 8259A PIC remapping, an Intel 8254 Programmable Interval Timer (PIT) configured at 50 Hz, 16550A COM1 UART and Limine linear framebuffer consoles, an interrupt-safe spinlock (`IrqSpinLock`), an alignment-aware bump allocator backed by physical RAM discovered from Limine's memory map, and genuine preemptive multitasking via x86_64 stack context switching (`switch_context`).

As its CA-6 specialization, Utkarsh Micro-OS implements a **Load- and Behavior-Adaptive Dynamic Time Quantum Round Robin Scheduler** using pure integer fixed-point EWMA burst tracking and ready-queue load thresholds. Across 30 host-side Rust unit/mechanism tests and 6 bare-metal QEMU integration test suites (TC1–TC6), all tests passed with zero lost synchronization updates (`1200/1200`) and clean invalid-operation rejection. On an identical 4-task mixed workload in QEMU, Dynamic Quantum RR reduced average response time by **20.0%** (`5.0 -> 4.0` ticks) and interactive turnaround time by **10.1%** (`69 -> 62` ticks) while preserving high CPU fairness (Jain's index `0.950–0.982`) and smoothly expanding quantum up to `10` ticks when contention fell.

---

## 2. Problem Statement

Undergraduate operating-systems learners typically interact with Linux as a black box or model scheduling policies in high-level simulators that abstract away interrupts, stack frames, memory alignment, and concurrency deadlocks. Conversely, production kernels like Linux span tens of millions of lines of code, making core mechanisms hard to isolate. Additionally, classical fixed-quantum Round Robin scheduling suffers from an intrinsic trade-off: a small fixed quantum increases responsiveness at the expense of frequent context-switch overhead, whereas a large fixed quantum reduces switching overhead at the expense of interactive response latency.

This project addresses both challenges by constructing a small, transparent, bare-metal Rust Micro-OS that makes every hardware–software interaction visible and directly evaluates a dynamic time quantum scheduler on real emulated x86_64 hardware.

---

## 3. Objectives

1. Boot a real `#![no_std]`, `#![no_main]` x86_64 Rust kernel via Limine v8.x in QEMU (hybrid BIOS + UEFI).
2. Establish dual kernel diagnostics via COM1 UART (`0x3F8`) and the Limine framebuffer with structured `[TICK=...][LEVEL][SUBSYS]` logs and machine-parseable `TRACE|` records.
3. Implement task representation (`TaskId`, `TaskControlBlock`, 5-state lifecycle), a circular FIFO `ReadyQueue`, and real x86_64 preemptive context switching with heap-allocated per-task stacks.
4. Implement a Round Robin scheduler driven by real Intel 8254 PIT hardware `IRQ0` interrupts.
5. Implement interrupt-safe kernel synchronization (`SpinLock` and `IrqSpinLock`) and an alignment-aware kernel memory allocator (`BumpAllocator`) over real Limine-discovered RAM.
6. Design, implement, and quantitatively evaluate a **Dynamic Time Quantum** specialization against baseline Static Round Robin on identical bare-metal workloads.
7. Validate all mechanisms through 30 host-side Rust tests, 6 bare-metal QEMU integration suites (TC1–TC6), Python trace analysis/plots, and a clearly labelled Hugging Face companion simulator.

---

## 4. Operating Systems Concepts Applied

- **Boot-to-Kernel Transition:** Firmware (BIOS/UEFI) → Limine v8.x ELF64 higher-half loader (`0xffffffff80000000`) → 64-bit Long Mode `_start` → hardware discovery (`MemoryMap`, `HHDM`, `Framebuffer`).
- **CPU Privilege, Segmentation & Interrupt Architecture:** x86_64 GDT, 64-bit TSS with dedicated Interrupt Stack Table (`IST1`) for `#DF`, 256-entry IDT Interrupt Gates (`0x8E`), 8259A PIC vector remapping (`32..47`), and EOI protocol.
- **Task Lifecycle & Context Switching:** `New -> Ready -> Running -> Blocked -> Terminated` finite-state machine; SysV AMD64 callee-saved vs caller-saved register preservation across hardware preemption and voluntary cooperative yields.
- **Preemptive CPU Scheduling:** FIFO ready-queue rotation, timer-driven quantum expiration, waiting time, response time, turnaround time, and Jain's fairness index $J = \frac{(\sum x_i)^2}{n \sum x_i^2}$.
- **Concurrency & Mutual Exclusion:** Atomic test-and-test-and-set spinlocks (`Acquire`/`Release`) and uniprocessor IRQ-deadlock prevention via `cli`/`sti` critical sections (`IrqSpinLock`).
- **Kernel Heap Management:** Constant-time $O(1)$ linear bump allocation, power-of-two alignment rounding, overflow checking, OOM handling, and arena-level reclamation.

---

## 5. System Architecture

Utkarsh Micro-OS uses a modular 9-subsystem architecture in which platform-independent OS mechanisms live in `src/lib.rs` (`#![no_std]`) and hardware-specific x86_64 layers live behind `#[cfg(all(target_os = "none", target_arch = "x86_64"))]`.

```mermaid
flowchart LR
    BOOT["Limine v8.x Bootloader\n(BIOS + UEFI ELF64)"] --> ENTRY["_start() Kernel Entry\nGDT/TSS + IDT + PIC"]
    ENTRY --> MEM["BumpAllocator (512 KiB)\nLimine Usable RAM via HHDM"]
    ENTRY --> PIT["Intel 8254 PIT (50 Hz)\nIRQ0 -> Vector 32"]
    MEM -->|"16 KiB Task Stacks"| TCB["TCB Table & ReadyQueue<16>"]
    PIT -->|"20 ms Interrupt Gate"| RT["Preemptive Runtime\n(on_pit_irq0 / yield_now)"]
    RT <-->|"IrqSpinLock"| SCHED["Round Robin + Dynamic Quantum\n(EWMA + Load Thresholds)"]
    SCHED <--> TCB
    RT -->|"Lock Released + PIC EOI"| CTX["x86_64 switch_context()\nNaked Assembly"]
    RT -->|"TRACE| Stream"| UART["COM1 UART (16B FIFO) +\nLimine Framebuffer"]
    UART -->|"traces/qemu_boot_run*.log"| PY["Python Trace Analyzer\n(CSV / JSON / Plots)"]
```

Full architectural details and the complete subsystem flow diagram are documented in [`docs/architecture.md`](architecture.md).

---

## 6. Design Decisions

Key engineering decisions (detailed with justifications in [`docs/design.md`](design.md)) include:
1. **Limine v8.x Higher-Half Boot:** Avoids legacy 16-bit MBR assembly fragility while exposing real physical memory maps, HHDM, and 32-bpp framebuffer hardware.
2. **Naked Assembly Interrupt & Context-Switch Stubs:** Uses stabilized `core::arch::naked_asm!` instead of unstable nightly `abi_x86_interrupt`, ensuring exact 16-byte SysV AMD64 stack alignment (`5 hardware pushes + 9 caller-saved pushes = 14 qwords` before `call`).
3. **Pure Integer Fixed-Point Math in Kernel:** Scales EWMA burst lengths by `10` (`ewma_burst_x10`) and Jain's fairness by `1000` (`jains_fairness_x1000`), avoiding SSE/x87 floating-point state inside `x86_64-unknown-none` interrupts.
4. **Lock-Free Per-Task CPU Tick Mirror (`TASK_CPU_TICKS`):** Lets tasks inspect exact PIT-accrued CPU ticks without taking `SCHEDULER.lock()` (keeping hardware interrupts enabled during task execution).
5. **50 Hz PIT + 16550A Hardware TX FIFO:** Resolved a genuine bare-metal interrupt livelock discovered at `100 Hz` / `Q = 1` under QEMU TCG (documented in [`docs/debugging-log.md`](debugging-log.md)).

---

## 7. Rust Implementation & `unsafe` Policy

Utkarsh Micro-OS leverages Rust's ownership, borrowing, strong enums (`TaskState`, `TickOutcome`, `AllocError`, `QueueError`, `SchedulerError`), and RAII guards (`SpinLockGuard`, `IrqSpinLockGuard`) so invalid transitions, forgotten unlocks, and out-of-bounds memory requests are prevented or handled explicitly via `Result<T, E>`.

Every `unsafe` block is minimized, isolated behind safe wrappers, and documented with `// SAFETY:` comments specifying exact preconditions and invariants (full audit table in [`docs/design.md`](design.md)):
- Hardware port I/O (`arch.rs`, `serial.rs`, `pic.rs`, `pit.rs`, `qemu_exit.rs`)
- CPU descriptor tables and interrupt stubs (`gdt.rs`, `idt.rs`)
- Context switch & stack setup (`task/context.rs`)
- Interior mutability & `cli`/`sti` (`sync/spinlock.rs`)
- Raw heap pointer management (`memory/bump.rs`, `main.rs`) and volatile framebuffer pixels (`drivers/framebuffer.rs`).

---

## 8. Task Management

Each task is represented by a `TaskControlBlock` (`src/task/tcb.rs`) containing:
- Unique `TaskId(u32)` and inline ASCII name (`[u8; 24]`).
- Validated `TaskState` (`New`, `Ready`, `Running`, `Blocked`, `Terminated`) enforcing legal OS state transitions (`Terminated` is strictly irreversible).
- `TaskContext` (`#[repr(C)]`, 7 callee-saved x86_64 registers: `r15, r14, r13, r12, rbx, rbp, rsp`).
- Heap-allocated 16 KiB kernel stack base/size and entry trampoline (`task_entry_trampoline`).
- Per-task `TaskMetrics`: arrival, first-run, and completion ticks; CPU ticks; wait ticks; context switches; preemptions; voluntary yields; `ewma_burst_x10`; and `preempt_streak`.

Runnable tasks wait in `ReadyQueue<16>` (`src/scheduler/ready_queue.rs`), a zero-allocation circular FIFO ring buffer that explicitly rejects full overflow (`QueueError::Full`) and duplicate task insertions (`QueueError::DuplicateTask`).

---

## 9. Scheduling

`Scheduler<MAX_TASKS>` (`src/scheduler/engine.rs`) implements both `SchedulingPolicy::StaticRoundRobin { quantum }` and `SchedulingPolicy::DynamicRoundRobin(DynamicQuantumConfig)`:
- On `dispatch_next()`, the scheduler dequeues the oldest waiting `TaskId`, evaluates the active quantum policy, transitions `Ready -> Running`, records `first_run_tick`, and increments `context_switches`.
- On `on_timer_tick()`, the scheduler charges `+1` wait tick to every `Ready` task and `+1` CPU tick to the `Running` task. Once `slice_ticks_used >= current_quantum`, it updates the task's EWMA burst and `preempt_streak`, transitions `Running -> Ready`, re-enqueues it at the FIFO tail, and dispatches the next ready task.
- Cooperative `yield_current()` records the shorter actual burst, resets `preempt_streak = 0`, and rotates the task to the FIFO tail so interactive workloads are accurately distinguished from CPU-bound tasks.

---

## 10. Timer and Interrupts

- **Dual 8259A PIC (`src/drivers/pic.rs`):** Initialized via ICW1–ICW4 to remap hardware IRQs `0..15` away from CPU exceptions `0..31` onto IDT vectors `32..47`, masking all lines initially and unmasking `IRQ0`.
- **Intel 8254 PIT (`src/timer/pit.rs`):** Channel 0 is programmed in Mode 3 Square Wave (`0x36` on port `0x43`) with 16-bit divisor `1,193,182 / 50 = 23,863` on port `0x40`, generating real hardware `IRQ0` interrupts every 20 ms.
- **IDT Dispatch (`src/kernel/idt.rs`):** Verified on boot with an explicit `int3` (`#BP`) self-test and over 317 live `IRQ0` ticks per QEMU run (`uptime = 6340 ms` in Run 1).

---

## 11. Synchronization

- **`SpinLock<T>` (`src/sync/spinlock.rs`):** Atomic test-and-test-and-set lock with `Acquire`/`Release` ordering, `core::hint::spin_loop()`, and contention counters (`acquisitions`, `contended_acquisitions`, `total_spins`).
- **`IrqSpinLock<T>`:** Saves `RFLAGS` (`IF` bit) and executes `cli` before acquiring the inner spinlock; on `Drop`, releases the spinlock **first** and restores `sti` only if interrupts were previously enabled. This prevents single-core IRQ deadlocks on shared kernel globals (`SCHEDULER`, `COM1`, `FRAMEBUFFER`, `KERNEL_ALLOCATOR`, and TC4's `SHARED_PROTECTED_COUNTER`).

---

## 12. Memory Management

`BumpAllocator` (`src/memory/bump.rs`) manages a `512 KiB` (`524,288 B`) kernel heap arena carved from real Limine `EntryType::USABLE` physical RAM (`phys=0x100000`, `HHDM=0xffff800000100000`):
- $O(1)$ power-of-two aligned allocation (`align_up` + `checked_add`).
- Explicit error handling for `NotInitialized`, `ZeroSize`, `InvalidAlignment`, `OutOfMemory`, and `InvalidRegion`.
- Tracks `bytes_used`, `peak_bytes_used`, `bytes_free`, `active_allocations`, `total_allocations`, `failed_allocations`, and `arena_resets`.
- Automatically resets `next = heap_start` whenever `active_allocations` returns to `0`.

---

## 13. Specialization Component: Dynamic Time Quantum

Implemented in `src/scheduler/dynamic_quantum.rs` with configurable bounds (`min=2, base=4, max=10, low_load=2, high_load=4`):

$$
Q(L, \text{EWMA}, s) =
\begin{cases}
\operatorname{clamp}(\lceil \text{EWMA} \rceil + 1,\; Q_{\min},\; Q_{\text{base}}) & \text{if } \text{yields} > 0 \land \text{EWMA} \le 0.6 \cdot Q_{\text{base}} \quad (\text{INTERACTIVE\_BURST\_FIT}) \\
\operatorname{clamp}(Q_{\text{base}} - (L - L_{\text{high}} + 1),\; Q_{\min},\; Q_{\text{base}}) & \text{if } L \ge L_{\text{high}} \quad (\text{HIGH\_LOAD\_TIGHTEN}) \\
\operatorname{clamp}(Q_{\text{base}} + 2s,\; Q_{\text{base}},\; Q_{\max}) & \text{if } L \le L_{\text{low}} \land s \ge 1 \quad (\text{LOW\_LOAD\_CPU\_EXPAND}) \\
Q_{\text{base}} & \text{otherwise} \quad (\text{BALANCED\_BASE})
\end{cases}
$$

where $L = \text{ready\_len} + 1$ is total runnable tasks and $s$ is the task's consecutive preemption streak. Every quantum decision is emitted in `TRACE|` records for offline verification.

---

## 14. Testing

Testing is strictly separated into:
1. **Host-Side Unit & Mechanism Tests (`cargo test`):** 30 tests across 8 files (`tests/*.rs`) covering TCB states, SysV stack alignment, FIFO wrap-around, Round Robin, all 4 Dynamic Quantum regimes, PIT math, multi-threaded `SpinLock`/`IrqSpinLock` contention, `BumpAllocator`, and boundary/invalid operations (**30/30 PASS**).
2. **Bare-Metal QEMU Integration Suite (`./scripts/run_all_tests.sh`):** Executes TC1–TC5 inside real QEMU (both Legacy BIOS Run 1, BIOS Run 2 for TC6 repeatability, and UEFI OVMF boot), exiting via port `0xF4` with status `33` (`PASS`).
3. **Companion HF Space Simulator Tests (`pytest`):** Verifies the Gradio simulator's Python engine independently (**2/2 PASS**).

---

## 15. Results

All bare-metal tests (TC1–TC5) passed on BIOS Run 1, BIOS Run 2 (TC6), and UEFI OVMF:

| Experiment | Policy | Completed | Ticks (Run 1 / Run 2) | Switches (Run 1 / Run 2) | Q-Adj | Avg Resp (R1) | Avg Wait (R1) | Avg TAT (R1) | Fairness (R1) |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **TC1** 2-Task Min | Static RR (Q=4) | 2 / 2 | 26 / 26 | 8 / 8 | 0 | 2.0 | 12.5 | 25.5 | 1.000 |
| **TC2A** 4-Task Mixed | Static RR (Q=4) | 4 / 4 | 80 / 73 | 28 / 27 | 0 | 5.0 | 50.0 | 68.5 | 0.977 |
| **TC2B** 4-Task Mixed | Dynamic RR (2..10) | 4 / 4 | 74 / 77 | 31 / 33 | 9 | **4.0** | **50.5** | **69.0** | 0.965 |
| **TC3** Boundary Q=1 | Static RR (Q=1) | 2 / 2 | 86 / 106 | 88 / 108 | 0 | 0.5 | 27.5 | 70.5 | 0.878 |
| **TC4** 6-Task Stress | Dynamic RR (2..10) | 6 / 6 | 55 / 48 | 29 / 25 | 10 | 5.0 | 41.3 | 50.5 | 0.982 |
| **TC5** Invalid Ops | Safety Checks | — | — | — | — | — | — | — | **ALL REJECTED** |

- **Synchronization Evidence (TC4):** `observed = 1200`, `expected = 1200` (`0` lost updates across 6 preempted tasks and 1,201 `IrqSpinLock` acquisitions).
- **Memory Allocator Evidence (TC4):** `98,304 B` used (`6 × 16 KiB` task stacks) out of `524,288 B` (`18.75%`), `0` valid failures, clean OOM/ZeroSize/BadAlign rejection and arena reclamation in TC5.

---

## 16. Performance Analysis

Detailed plots and tables appear in [`docs/performance-analysis.md`](performance-analysis.md) and `results/fig1..fig4.png`:
- **Interactive Responsiveness Gain:** In TC2B vs TC2A (Run 1), tightening $Q$ under `L=4` cut overall average response time by **20.0%** (`5.0 -> 4.0` ticks) and improved `ui_interact` turnaround by **10.1%** (`69 -> 62` ticks) and response time by **25.0%** (`4 -> 3` ticks).
- **Adaptive Load Scaling:** In TC4, as 6 tasks drained to 1, Dynamic Quantum smoothly stepped `Q = 2 -> 3 -> 4 -> 10` (`q_adj = 10`), protecting responsiveness at high load and amortizing switches at low load.
- **Boundary Overhead Confirmation:** `TC3 (Q=1)` triggered **11× more context switches** (`88` vs `8` in TC1), validating our $Q_{\min} = 2$ floor.
- **Real Hardware Variance (TC6):** `TC1` repeated with zero variance (`Δ = 0`), while multi-task yield workloads showed realistic `±3–7` tick variance caused by asynchronous PIT edges under QEMU TCG emulation — highlighting the crucial gap between ideal simulation and real hardware execution.

---

## 17. Limitations & Lessons Learned

- **Limitations (see [`docs/limitations.md`](limitations.md)):** Uniprocessor only (no SMP), Ring-0 kernel-only tasks (no Ring-3 user mode or per-process page tables), arena-only reclamation in `BumpAllocator`, static `MAX_TASKS = 16`, legacy 8259A/8254 instead of APIC, and synchronous serial tracing inside `IRQ0`.
- **Key Lessons Learned:**
  1. Never annotate `pushfq; pop; cli` inline assembly with `nomem, preserves_flags` — LLVM optimization assumptions must strictly match hardware side effects.
  2. Real ISR latency must remain strictly smaller than the hardware timer period; printing verbose serial logs inside a 100 Hz `Q = 1` IRQ causes genuine interrupt livelock.
  3. Always release scheduler spinlocks and acknowledge PIC EOI carefully before executing `switch_context` so incoming tasks never deadlock or starve future timer interrupts.

---

## 18. Future Work

1. Replace `BumpAllocator` with a **Free-List / Linked-List** or **Slab + Page-Frame Allocator** supporting per-block deallocation.
2. Add **Ring-3 User Mode**, per-process CR3 virtual address spaces, and a `syscall`/`sysret` interface.
3. Migrate from legacy 8259A PIC + 8254 PIT to **Local APIC / IOAPIC** and multi-core SMP bring-up to measure real hardware lock contention.
4. Buffer kernel `TRACE|` records in a lock-free ring buffer flushed asynchronously outside `IRQ0` to enable `1000 Hz` high-resolution ticks.

---

## 19. References

1. Remzi H. Arpaci-Dusseau & Andrea C. Arpaci-Dusseau, *Operating Systems: Three Easy Pieces (OSTEP)*, 2023.
2. Abraham Silberschatz, Peter B. Galvin, Greg Gagne, *Operating System Concepts*, 10th Edition, Wiley.
3. Philipp Oppermann, *Writing an OS in Rust* (`os.phil-opp.com`).
4. Limine Bootloader Protocol Specification (`github.com/limine-bootloader/limine`, v8.x).
5. Intel 64 and IA-32 Architectures Software Developer's Manual, Volume 3A: System Programming Guide.
6. OSDev Wiki — *8259 PIC*, *Programmable Interval Timer*, *Serial Ports*, *GDT/IDT/TSS* (`wiki.osdev.org`).
7. CA-6 Course Specification — *Operating System Concepts: CA6 Rust Micro-OS Engineering Project* (`github.com/sujeetjagtap/Operating-System-Concepts`).

---

## 20. Individual Contribution Statement & AI Usage Disclosure

### Individual Contribution Statement
This is an **individual CA-6 project** completed solely by **Utkarsh**, covering 100% of architecture design, bare-metal Rust kernel engineering, Limine/QEMU build automation, host and QEMU testing, kernel debugging, Python trace analysis, documentation, and the Hugging Face companion simulator.

### Responsible AI Usage Disclosure (CA-6 Sections 25 & 42)
In accordance with the CA-6 Generative AI Policy:
- **How AI Assisted:** Generative AI (Antigravity / Google DeepMind) was used as an engineering assistant for Rust `#![no_std]` syntax, Limine v8 linker/config scaffolding, naked assembly ABI verification, host unit-test generation, Python Matplotlib trace analysis, and documentation structuring.
- **Verification & Ownership:** Every single subsystem was compiled natively on Ubuntu 22.04 WSL, debugged against real compiler errors (`E0432`, `E0503`, `E0133`) and real bare-metal QEMU failures (`IrqSpinLock` inline-asm options, 100 Hz `Q = 1` COM1 interrupt livelock), and verified through reproducible executions (`30/30` host tests + BIOS Run 1/Run 2 + UEFI OVMF boot). No test results, traces, logs, or performance metrics were fabricated; all reported numbers were parsed directly from captured QEMU serial output. The author understands and takes full technical responsibility for every line of submitted kernel code and every `unsafe` invariant.
