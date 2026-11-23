# Utkarsh Micro-OS — System Architecture

## 1. Architectural Overview

**Utkarsh Micro-OS** follows a clean, layered, modular monolithic micro-kernel architecture for `x86_64`, engineered to make core operating-system mechanisms directly observable through structured serial traces and graphical framebuffer logs.

Platform-independent OS mechanisms (`task::tcb`, `scheduler`, `sync::spinlock`, `memory::bump`, `timer::clock`, `timer::pit::compute_divisor`) live in `src/lib.rs` (`#![no_std]`) so the **exact same code** executes inside both:
1. The bare-metal `x86_64-unknown-none` Limine kernel (`src/main.rs`), and
2. The host-side Rust unit/mechanism verification suite (`tests/*.rs`).

---

## 2. Architecture Diagram (Data & Control Flow)

The diagram below shows both **control flow** (boot sequence, IRQ0 preemption, context switching) and **data flow** (Limine memory map -> BumpAllocator -> task stacks, TCB metrics -> Dynamic Quantum engine -> `TRACE|` serial pipeline -> Python analysis).

```mermaid
flowchart TD
    subgraph HW["Hardware / QEMU x86_64 (q35 + BIOS/UEFI)"]
        CPU["x86_64 CPU (Long Mode, Ring 0)"]
        PIT["Intel 8254 PIT Channel 0 (50 Hz / 20 ms)"]
        PIC["Dual 8259A PIC (Remapped IRQ 0..15 -> Vec 32..47)"]
        UART["16550A COM1 UART (0x3F8, 16B TX FIFO)"]
        FB["Linear Framebuffer (1024x768 @ 32bpp)"]
        RAM["Physical RAM (124 MiB Usable via HHDM)"]
        DBGEXIT["QEMU ISA Debug Exit (Port 0xF4)"]
    end

    subgraph BOOT["Boot & Architecture Layer"]
        LIMINE["Limine v8.x Bootloader (ELF64 Higher-Half 0xffffffff80000000)"]
        ENTRY["_start() Kernel Entry (src/main.rs)"]
        GDTIDT["GDT + 64-bit TSS (IST1 #DF) & 256-entry IDT (src/kernel/gdt.rs, idt.rs)"]
    end

    subgraph MEMSYNC["Memory & Synchronization Core"]
        BUMP["BumpAllocator + IrqSpinLock (512 KiB Heap @ 0xffff800000100000)"]
        SYNC["SpinLock<T> & IrqSpinLock<T> (cli/sti Critical Sections)"]
    end

    subgraph TASKLAYER["Task & Preemptive Runtime Layer"]
        TCB["TCB Table (MAX_TASKS=16: TaskId, TaskState, Metrics, 16 KiB Stack)"]
        CTX["x86_64 switch_context() Naked ASM (r15..r12, rbx, rbp, rsp)"]
        RUNTIME["Kernel Runtime (src/kernel/runtime.rs: spawn, yield_now, exit, on_pit_irq0)"]
    end

    subgraph SCHED["Scheduler & CA-6 Specialization Layer"]
        RQ["Circular FIFO ReadyQueue<16>"]
        RR["Round Robin Engine (src/scheduler/engine.rs)"]
        DYN["Dynamic Time Quantum Specialization (EWMA Burst + Load Thresholds)"]
    end

    subgraph OBS["Diagnostics & Offline Analysis Layer"]
        LOG["Structured Logger (kinfo!/ktrace!)"]
        TRACE["COM1 Trace Log (traces/qemu_boot_run*.log)"]
        PY["Python Analyzer (scripts/analyze_traces.py -> CSV/JSON/Plots)"]
    end

    %% Boot & Init Control Flow
    LIMINE -->|"Loads ELF64 + MemoryMap + HHDM + Framebuffer"| ENTRY
    RAM -->|"Usable Region phys=0x100000"| BUMP
    ENTRY -->|"Init GDT/TSS/IDT + int3 self-test"| GDTIDT
    ENTRY -->|"Configure 50 Hz Divisor=23863"| PIT
    ENTRY -->|"Remap & Unmask IRQ0"| PIC
    ENTRY -->|"Init 512 KiB Kernel Arena"| BUMP

    %% Timer Interrupt & Preemption Control Flow
    PIT -->|"Periodic IRQ0 (every 20 ms)"| PIC
    PIC -->|"Vector 32 Interrupt Gate"| GDTIDT
    GDTIDT -->|"irq0_timer_stub saves caller regs"| RUNTIME
    RUNTIME -->|"1. TickClock++ & 2. on_timer_tick()"| RR

    %% Scheduler Data & Decision Flow
    BUMP -->|"16 KiB aligned kernel stacks"| TCB
    TCB <-->|"Task state & EWMA metrics"| RR
    RQ <-->|"FIFO Enqueue / Dequeue"| RR
    RR -->|"Ready len + TaskMetrics"| DYN
    DYN -->|"QuantumDecision (Q in 2..10 + Reason)"| RR
    RR -->|"TickOutcome::Preempted(from, to)"| RUNTIME
    RUNTIME -->|"Release IrqSpinLock, send PIC EOI, switch"| CTX
    CTX -->|"Restores target RSP/regs + ret/iretq"| CPU

    %% Synchronization Protection
    SYNC -.->|"Protects Scheduler, COM1, FB, Heap, TC4 Counter"| RUNTIME
    SYNC -.->|"Protects Shared Counter"| TCB

    %% Diagnostics & Offline Analysis Flow
    RUNTIME -->|"DISPATCH / PREEMPT / YIELD / TERMINATE"| LOG
    LOG -->|"Structured logs"| FB
    LOG -->|"TRACE| pipe records"| UART
    UART -->|"QEMU -serial stdio"| TRACE
    TRACE -->|"Parsed by Python"| PY
    ENTRY -->|"Pass (0x10->33) / Fail (0x11->35)"| DBGEXIT
```

---

## 3. Layer-by-Layer Responsibility Breakdown

| Layer | Module(s) | Core Responsibility |
|---|---|---|
| **Boot & Entry** | `src/main.rs`, `linker.ld`, `limine.conf` | Higher-half ELF64 boot via Limine protocol, hardware discovery (MemoryMap, HHDM, Framebuffer), ordered subsystem initialization, QEMU exit signaling. |
| **Hardware Abstraction & Drivers** | `src/kernel/arch.rs`, `src/drivers/*` | Ring-0 port I/O (`inb`/`outb`/`outl`), 16550A COM1 serial driver (16-byte TX FIFO), Limine framebuffer 8×8 font console, dual 8259A PIC driver, QEMU `isa-debug-exit`. |
| **CPU Tables & Interrupts** | `src/kernel/gdt.rs`, `src/kernel/idt.rs` | 64-bit GDT, TSS with IST1 Double Fault stack, 256-entry IDT with naked assembly stubs preserving SysV AMD64 stack alignment. |
| **Timer Subsystem** | `src/timer/pit.rs`, `src/timer/clock.rs` | 8254 PIT Channel 0 divisor calculation and programming (50 Hz), lock-free atomic `TickClock` and uptime calculation. |
| **Synchronization** | `src/sync/spinlock.rs` | Atomic `SpinLock<T>` with contention counters and `IrqSpinLock<T>` masking maskable IRQs across kernel critical sections. |
| **Memory Subsystem** | `src/memory/bump.rs` | Alignment-aware `BumpAllocator`, overflow-safe bounds checks, OOM handling, automatic zero-active arena reclamation, `GlobalAlloc` adapter. |
| **Task Management** | `src/task/tcb.rs`, `src/task/context.rs` | `TaskControlBlock`, validated state transitions, integer fixed-point EWMA telemetry, SysV-aligned initial stack setup, naked `switch_context`. |
| **Scheduler & Specialization** | `src/scheduler/*` | Circular FIFO `ReadyQueue`, `Scheduler<16>` supporting both `StaticRoundRobin` and `DynamicRoundRobin` (`compute_dynamic_quantum`), fairness and latency summaries. |
| **Integrated Runtime & Demo** | `src/kernel/runtime.rs`, `src/kernel/demo.rs` | Connects hardware `IRQ0` to `Scheduler<16>` and `switch_context`, runs controlled bare-metal tests TC1–TC5, emits `TRACE|` logs. |
| **Analysis & Visualization** | `scripts/analyze_traces.py`, `hf-space/` | Parses genuine QEMU serial logs into CSV/JSON/plots; companion Gradio simulator visualizes scheduler behavior interactively. |

---

## 4. Interrupt-to-Context-Switch Execution Path

A real preemptive context switch in **Utkarsh Micro-OS** traverses this exact sequence:

1. A kernel task runs with CPU `IF = 1` inside its dedicated 16 KiB stack carved from `KERNEL_ALLOCATOR`.
2. After 20 ms, the Intel 8254 PIT asserts `IRQ0` to the Master 8259A PIC.
3. The PIC raises vector `32`; the CPU automatically disables `IF` (Interrupt Gate `0x8E`), pushes `SS, RSP, RFLAGS, CS, RIP` onto the task's kernel stack, and jumps to `irq0_timer_stub`.
4. `irq0_timer_stub` pushes all 9 SysV caller-saved registers (`rax, rcx, rdx, rsi, rdi, r8..r11`), guaranteeing 16-byte stack alignment before calling `on_pit_irq0()`.
5. `on_pit_irq0()` increments `SYSTEM_CLOCK`, acquires `SCHEDULER` under `IrqSpinLock`, advances `Scheduler::on_timer_tick()`, increments lock-free `TASK_CPU_TICKS[id]`, and — if the task's dynamic or static quantum expired — obtains raw `*mut TaskContext` / `*const TaskContext` pointers for the outgoing and incoming tasks.
6. **Crucial Lock Discipline:** `SCHEDULER` is dropped **before** trace output and **before** calling `switch_context`.
7. `on_pit_irq0()` emits the `TRACE|PREEMPT|...` record over COM1, sends `pic::end_of_interrupt(0)`, and calls `switch_context(old_ctx, new_ctx)`.
8. `switch_context` saves callee-saved registers (`r15..r12, rbx, rbp, rsp`) of the outgoing task, restores the incoming task's callee-saved registers and `rsp`, and executes `ret`:
   - If the incoming task is brand new, `ret` enters `task_entry_trampoline()`, which runs `sti` and calls the task's Rust entry function.
   - If the incoming task was previously preempted, `ret` returns back into `on_pit_irq0()` on that task's stack → `irq0_timer_stub` pops all 9 caller-saved registers → `iretq` atomically restores `RIP`, `CS`, and `RFLAGS (IF=1)`.
