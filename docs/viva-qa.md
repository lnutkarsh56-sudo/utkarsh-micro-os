# Utkarsh Micro-OS — CA-6 / CA-7 Individual Viva Questions & Model Answers

Covers all **20 official faculty viva questions** from CA-6 Section 32 plus **5 specialization questions** on Dynamic Time Quantum Round Robin, tied directly to Utkarsh Micro-OS's exact code and verified QEMU evidence.

---

## Official CA-6 Section 32 Viva Questions (1–20)

### 1. What happens immediately after the kernel starts?
Limine v8.x loads our ELF64 higher-half kernel at `0xffffffff80000000` in 64-bit Long Mode and jumps to `_start()` in `src/main.rs`. Immediately:
1. `_start` disables interrupts (`cli`).
2. Initializes COM1 UART (`0x3F8`, 16-byte TX FIFO) and the Limine 32-bpp framebuffer console (`1024×768`).
3. Verifies Limine's `BaseRevision` (`rev 2`).
4. Scans Limine's `MemoryMapRequest` + `HhdmRequest`, discovers `124 MiB` of usable RAM, and initializes `KERNEL_ALLOCATOR` (`BumpAllocator`, `512 KiB` at `phys=0x100000`, `virt=0xffff800000100000`).
5. Loads our custom 64-bit GDT + TSS (with IST1 Double Fault stack) and 256-entry IDT, then runs an `int3` (`#BP`) self-test.
6. Remaps the dual 8259A PIC to vectors `32..47`, programs Intel 8254 PIT Channel 0 to 50 Hz (`divisor = 23863`), unmasks `IRQ0`, enables interrupts (`sti`), confirms live timer ticks, and launches the integrated TC1–TC5 suite.

### 2. How is a task represented?
Each task is represented by a `TaskControlBlock` (`src/task/tcb.rs`) stored in the fixed-size kernel task table (`MAX_TASKS = 16`). It holds:
- `TaskId(u32)` and inline ASCII name (`[u8; 24]`).
- `TaskState` (`New`, `Ready`, `Running`, `Blocked`, `Terminated`) with strict validated transitions.
- `TaskContext` (`#[repr(C)]`, 7 callee-saved x86_64 registers: `r15, r14, r13, r12, rbx, rbp, rsp`).
- Its dedicated 16 KiB kernel stack pointer/size (`KERNEL_ALLOCATOR.alloc_stack`) and entry function + argument.
- Scheduling & telemetry fields (`current_quantum`, `slice_ticks_used`, `ewma_burst_x10`, `preempt_streak`, CPU ticks, wait ticks, response/completion ticks).

### 3. How does the scheduler select the next task?
`Scheduler::dispatch_next()` (`src/scheduler/engine.rs`) dequeues the front `TaskId` from the circular FIFO `ReadyQueue<16>`, computes its time quantum (fixed `Q` for Static RR, or adaptive `compute_dynamic_quantum()` for Dynamic RR), transitions the task `Ready -> Running`, resets `slice_ticks_used = 0`, records `first_run_tick` if first dispatch, and returns the `DispatchInfo` so the runtime can perform `switch_context`.

### 4. Why did you choose Round Robin?
Round Robin provides starvation-free, time-sliced CPU sharing with bounded worst-case response time $O(L \cdot Q)$ and clean FIFO semantics. It serves as an ideal baseline for evaluating our CA-6 specialization (**Dynamic Time Quantum**), allowing direct apples-to-apples measurement of response latency, turnaround time, fairness, and switching overhead on identical bare-metal workloads.

### 5. What triggers a scheduling decision?
Three distinct kernel events trigger scheduling in `src/kernel/runtime.rs`:
1. **Hardware Timer Preemption (`on_pit_irq0`):** When the running task's `slice_ticks_used >= current_quantum` on a 50 Hz PIT `IRQ0`.
2. **Cooperative Voluntary Yield (`yield_now`):** When an interactive/balanced task voluntarily releases the CPU before its quantum expires.
3. **Task Termination (`exit_current_task`) or Blocking (`block_current`):** When the running task finishes or blocks and the next ready task must be dispatched.

### 6. What happens during a timer tick?
Every 20 ms, the Intel 8254 PIT asserts `IRQ0` → 8259A PIC raises vector `32` → CPU pushes `SS, RSP, RFLAGS, CS, RIP` and clears `IF` → `irq0_timer_stub` pushes all 9 SysV caller-saved registers and calls `on_pit_irq0()`. Inside `on_pit_irq0()`:
1. Increments `SYSTEM_CLOCK`.
2. Locks `SCHEDULER`, calls `sched.on_timer_tick()` (charging wait ticks to Ready tasks and CPU ticks to the Running task), and updates lock-free `TASK_CPU_TICKS[id]`.
3. Releases `SCHEDULER` **before** logging or switching.
4. If the quantum expired, emits `TRACE|PREEMPT|...`, sends PIC EOI (`pic::end_of_interrupt(0)`), and calls `switch_context(old_ctx, new_ctx)`.
5. On return, `irq0_timer_stub` pops the 9 caller-saved registers and runs `iretq`, atomically restoring `RIP`, `CS`, and `RFLAGS (IF=1)`.

### 7. How is shared kernel data protected?
Shared kernel state (`SCHEDULER`, `COM1`, `FRAMEBUFFER`, `KERNEL_ALLOCATOR`, and TC4's `SHARED_PROTECTED_COUNTER`) is wrapped in `IrqSpinLock<T>` (`src/sync/spinlock.rs`). On `lock()`, it saves the CPU's interrupt flag (`IF`), runs `cli` to disable maskable interrupts, and acquires an atomic `Acquire`/`Release` spinlock. On `Drop`, it releases the atomic lock **first** and then restores `IF` (`sti` if previously enabled).

### 8. Why is synchronization required?
Without synchronization, two preemptively scheduled tasks performing read-modify-write (`*counter += 1`) can interleave across a timer tick and lose updates (data race). Furthermore, on a single-core kernel, using a plain `SpinLock` *without* disabling interrupts causes an immediate deadlock if `IRQ0` fires while a task holds `SCHEDULER` or `COM1`. `IrqSpinLock` prevents both data races and single-core IRQ deadlocks, verified by `1200/1200` exact increments in TC4.

### 9. How does your allocator work?
`BumpAllocator` (`src/memory/bump.rs`) maintains a monotonically advancing pointer `next` inside a `512 KiB` arena mapped from real usable Limine RAM. On `allocate(size, align)`, it validates `size > 0` and power-of-two `align`, rounds `next` upward via checked `align_up`, checks `alloc_end <= heap_end`, advances `next`, and updates telemetry (`bytes_used`, `peak_bytes_used`, `active_allocations`) in $O(1)$ time. On `deallocate`, it decrements `active_allocations` and resets `next = heap_start` automatically once `active_allocations == 0`.

### 10. What happens when allocation fails?
`BumpAllocator::allocate` never panics or corrupts memory. It increments `failed_allocations` and returns an explicit `Err(AllocError::OutOfMemory)` (or `ZeroSize`, `InvalidAlignment`, `NotInitialized`), and the `GlobalAlloc` adapter returns `core::ptr::null_mut()`. This is verified in both `tests/memory_tests.rs` and bare-metal QEMU `TC5`.

### 11. Where is `unsafe` used and why?
`unsafe` is strictly confined to low-level hardware operations Rust cannot statically verify:
- x86_64 port I/O (`inb`/`outb`/`outl`) and `cli`/`sti`/`hlt`/`rdtsc` (`src/kernel/arch.rs`, drivers).
- Loading GDT/TSS/IDT (`lgdt`, `retfq`, `ltr`, `lidt`) and naked assembly interrupt/context-switch stubs (`gdt.rs`, `idt.rs`, `task/context.rs`).
- `UnsafeCell` interior mutability in `SpinLock<T>` (`sync/spinlock.rs`).
- Raw pointer arena initialization and stack zeroing in `BumpAllocator` (`memory/bump.rs`) and volatile framebuffer pixel writes (`drivers/framebuffer.rs`).

### 12. What invariant does your `unsafe` code rely on?
Key invariants documented in `// SAFETY:` comments across the codebase:
- `switch_context` is invoked **only** with `IF = 0` and **zero** spinlocks held, on valid `'static` TCB context pointers and 16-byte-aligned stacks (`rsp % 16 == 8` on function entry).
- `IrqSpinLockGuard::drop` always releases the atomic lock **before** executing `sti`.
- `irq0_timer_stub` preserves exact 16-byte stack alignment (`5 + 9 = 14` qwords) before calling Rust code.
- `BumpAllocator::init` receives an exclusively owned, mapped, writable HHDM memory range validated by Limine's memory map.

### 13. What happens if two tasks access the same resource?
If both tasks access `SHARED_PROTECTED_COUNTER` via `IrqSpinLock::lock()`, the first task disables local interrupts and takes the atomic lock, completing its read-modify-write atomically before releasing the lock and re-enabling interrupts. Neither task can preempt the other mid-update, guaranteeing zero lost updates (`1200/1200` in TC4). In our multi-threaded host test (`tests/sync_tests.rs`), competing OS threads spin via `core::hint::spin_loop()` until the owner releases with `Ordering::Release`.

### 14. How did you test the scheduler?
Using a two-tier testing strategy:
1. **Host-side Rust tests (`cargo test`):** 30 tests validating FIFO queue ordering/wrap-around, state transitions, Round Robin alternation, cooperative yields, blocking/unblocking, all 4 Dynamic Quantum regimes, clamping, and boundary/invalid configs.
2. **Bare-metal QEMU integration tests (`scripts/run_all_tests.sh`):** Running real tasks on real stacks under 50 Hz PIT preemption across TC1–TC6 (2-task baseline, 4-task Static vs Dynamic comparison, `Q=1` boundary, 6-task stress + sync, invalid ops, and Run 1 vs Run 2 repeatability).

### 15. How did you establish that the scheduler is actually working?
We do not rely on "it runs." Every dispatch, voluntary yield, hardware `IRQ0` preemption, quantum decision (`reason`, `runnable`, `ewma_x10`, `streak`), and termination emits a structured `TRACE|...` line over COM1 (`traces/qemu_boot_run1.log` & `run2.log`). `scripts/analyze_traces.py` parses these real logs to reconstruct Gantt timelines, verify exact task completion, compute waiting/response/turnaround times and Jain's fairness, and generate 4 empirical PNG charts in `results/`.

### 16. How is your Micro-OS different from Linux?
Linux is a mature multi-core SMP OS with Ring-3 virtual-memory isolation, EEVDF virtual-deadline scheduling, Buddy/SLUB allocators, tickless APIC timers, and VFS/device frameworks. Utkarsh Micro-OS is a single-core Ring-0 educational kernel with a 16-task FIFO Round Robin + Dynamic Quantum scheduler, 50 Hz 8254 PIT, `IrqSpinLock`, and 512 KiB `BumpAllocator` — deliberately minimal so every hardware-to-kernel transition is transparent.

### 17. What did CA-5 teach you that helped this project?
Observing real Linux CPU allocation, context switches, and hardware timer behavior in CA-5 showed that real systems have measurable ISR latency, timer jitter, and scheduling-overhead trade-offs that pure mathematical models hide — directly preparing us to diagnose our 100 Hz `Q = 1` COM1 interrupt livelock and interpret Run 1 vs Run 2 TCG jitter accurately.

### 18. What CA-4 research question could be extended into your Micro-OS?
*"How does adapting Round Robin time quantum to system load and task burst behavior trade off interactive response time against context-switch overhead and CPU fairness?"* — directly implemented and measured via TC2A (Static RR) vs TC2B (Dynamic RR) and TC4 (6-to-1 load scaling) in Utkarsh Micro-OS.

### 19. What would you implement next?
1. A **Free-List / Page-Frame Allocator** to reclaim individual freed heap blocks and manage 4 KiB physical frames.
2. **Lock-free in-memory trace ring buffer** drained outside `IRQ0` so serial I/O never adds latency to timer interrupts.
3. **Ring-3 User Mode + Syscall interface** (`syscall`/`sysret`) with per-task page tables.

### 20. What is the most important limitation of your current system?
It runs **single-core in Ring-0 only** without per-task virtual memory protection or individual heap block reclamation (bump allocator resets only when all active allocations drop to zero). A buggy task could overwrite another task's memory, and true multi-core lock contention cannot occur on bare metal until SMP/APIC bring-up is added.

---

## Bonus Specialization Viva Questions (Dynamic Quantum Engineering)

### 21. How does your Dynamic Time Quantum algorithm decide the quantum?
`compute_dynamic_quantum()` (`src/scheduler/dynamic_quantum.rs`) uses pure integer math on two live signals — runnable count $L = \text{ready\_len} + 1$ and per-task history (`ewma_burst_x10`, `voluntary_yields`, `preempt_streak`):
- Short-burst yielding tasks get `INTERACTIVE_BURST_FIT` ($\lceil \text{EWMA} \rceil + 1$).
- High load ($L \ge 4$) triggers `HIGH_LOAD_TIGHTEN` down toward `min_quantum = 2`.
- Low load ($L \le 2$) with consecutive preemptions (`streak >= 1`) triggers `LOW_LOAD_CPU_EXPAND` (`+2` ticks per streak up to `max_quantum = 10`).
- Moderate load uses `BALANCED_BASE` (`4` ticks).

### 22. Why did you use integer fixed-point `ewma_burst_x10` instead of `f64`?
Our `x86_64-unknown-none` target compiles with `-mmx,-sse,-sse2,+soft-float` so timer interrupts do not corrupt or require saving 512-byte XMM/FPU register state. Integer fixed-point (`×10` for EWMA, `×1000` for Jain's fairness) is fast, deterministic, and completely free of FPU register hazards.

### 23. What did the real QEMU numbers show for Static RR vs Dynamic RR?
In `TC2A` vs `TC2B` (Run 1), Dynamic RR cut average response time by **20.0%** (`5.0 -> 4.0` ticks), cut interactive task `ui_interact` turnaround by **10.1%** (`69 -> 62` ticks) and response time by **25.0%** (`4 -> 3` ticks), performed `9` live quantum adaptations, and kept fairness at `0.950`, at the modest cost of `4` extra context switches (`27 -> 31`) during the high-load phase.

### 24. Why did `TC3 (Q = 1)` hit a timeout at 100 Hz during development, and how did you fix it?
At 100 Hz (10 ms/tick), printing a ~135-byte `TRACE|PREEMPT` line byte-by-byte over COM1 under QEMU TCG exceeded 10 ms. Because `Q = 1` preempted on every tick, the next PIT tick arrived before `iretq`, causing **interrupt livelock**. We fixed it cleanly by enabling the 16550A 16-byte hardware TX FIFO, tracking per-task CPU ticks lock-free (`TASK_CPU_TICKS`), moving PIC EOI right before `switch_context`, and tuning PIT to 50 Hz (20 ms/tick).

### 25. Is the Hugging Face Space running your actual Rust kernel?
**No.** As explicitly stated on the Space UI and `hf-space/README.md`, the Hugging Face Space is a **Python/Gradio educational scheduler simulator** implementing the exact same scheduling equations so users can interactively explore ready-queue states, dynamic quantum curves, waiting time, and turnaround time in a browser. The real bare-metal Rust kernel executes via Limine inside QEMU.
