# Utkarsh Micro-OS — Detailed Design Decisions

## 1. Key Architectural & Design Decisions

### 1.1 Higher-Half Limine Bootloader vs Legacy Custom MBR
- **Decision:** Use **Limine v8.x** (`limine = "0.5"` crate) with a higher-half ELF64 kernel mapped at `0xffffffff80000000` and packaged as a hybrid BIOS + UEFI ISO via `xorriso`.
- **Rationale:** Writing a custom 16-bit real-mode MBR bootloader obscures OS-level mechanisms behind brittle assembly paging boilerplate. Limine enters `_start` directly in 64-bit Long Mode with a verified physical memory map, Higher-Half Direct Map (HHDM), and graphical framebuffer, enabling immediate focus on scheduling, timer interrupts, synchronization, and memory allocation.

### 1.2 Dual-Target `#![no_std]` Library Architecture
- **Decision:** Separate platform-independent kernel mechanisms (`src/lib.rs`, `#![no_std]`) from bare-metal x86_64 hardware glue (`#[cfg(all(target_os = "none", target_arch = "x86_64"))]`) and gate the `#![no_main]` kernel binary (`src/main.rs`) behind Cargo feature `kernel`.
- **Rationale:** Allows `cargo test` on the Ubuntu 22.04 WSL host to verify 30 deterministic unit & mechanism tests on the **exact same Rust types and functions** compiled into the bare-metal kernel, while keeping host tests cleanly distinct from bare-metal QEMU integration runs.

### 1.3 Real Preemptive Multitasking via Naked x86_64 `switch_context`
- **Decision:** Implement genuine hardware context switching (`src/task/context.rs`) with per-task 16 KiB stacks allocated from `KERNEL_ALLOCATOR`, rather than a simulated tick loop.
- **Rationale:** Satisfies CA-6's core requirement ("do not claim a simulated mechanism is a working hardware-level kernel mechanism"). Splitting register preservation across `irq0_timer_stub` (9 caller-saved GPRs + CPU `iretq` frame) and `switch_context` (7 callee-saved GPRs) preserves all 16 GPRs + `RIP` + `RFLAGS` cleanly with zero unstable Rust nightly language features.

### 1.4 Integer Fixed-Point Telemetry (Zero Kernel Floating Point)
- **Decision:** Represent per-task burst EWMA as `ewma_burst_x10` (scaled ×10) and Jain's fairness index as `jains_fairness_x1000` (scaled ×1000).
- **Rationale:** The `x86_64-unknown-none` target disables SSE/MMX (`soft-float`) so interrupts do not need expensive `FXSAVE`/`XSAVE` context saves. Pure integer fixed-point math avoids all FPU/SSE state hazards inside `on_pit_irq0()`.

### 1.5 Specialization Design: Load- & Behavior-Adaptive Dynamic Time Quantum
Classical Round Robin faces an unavoidable fixed-quantum trade-off:
- Small fixed $Q$ → good interactive responsiveness, but high preemption overhead.
- Large fixed $Q$ → low switching overhead, but poor response latency for short bursts (degenerates toward FCFS).

**Utkarsh Micro-OS** computes a per-dispatch quantum $Q \in [Q_{\min}, Q_{\max}]$ (default `[2, 10]`, `base = 4`) from two live kernel signals:
1. **Interactive Burst Fit (`INTERACTIVE_BURST_FIT`):** If `voluntary_yields > 0` and `ewma_burst_x10 <= 6 * base_quantum`, assign $Q = \text{clamp}(\lceil \text{EWMA} \rceil + 1, Q_{\min}, Q_{\text{base}})$.
2. **High-Load Tightening (`HIGH_LOAD_TIGHTEN`):** If runnable tasks $L = \text{ready\_len} + 1 \ge L_{\text{high}}$ (default `4`), tighten $Q = \text{clamp}(Q_{\text{base}} - (L - L_{\text{high}} + 1), Q_{\min}, Q_{\text{base}})$ to bound worst-case response delay $O(L \cdot Q)$.
3. **Low-Load CPU-Bound Expansion (`LOW_LOAD_CPU_EXPAND`):** If $L \le L_{\text{low}}$ (default `2`) and `preempt_streak >= 1`, expand $Q = \text{clamp}(Q_{\text{base}} + 2 \cdot \text{preempt\_streak}, Q_{\text{base}}, Q_{\max})$ to amortize context-switch overhead when few tasks compete.
4. **Balanced Nominal (`BALANCED_BASE`):** Otherwise assign $Q_{\text{base}}$.

### 1.6 Synchronization: Why `IrqSpinLock` Over Plain `SpinLock`
On a single-core CPU, holding a plain `SpinLock` across an enabled-interrupt region causes an instant self-deadlock if PIT `IRQ0` fires and tries to acquire the same lock (`SCHEDULER` or `COM1`). `IrqSpinLock<T>` saves `RFLAGS`, disables interrupts (`cli`), acquires the atomic spinlock, and releases the spinlock **before** restoring `IF` on drop.

### 1.7 Memory Management: Alignment-Aware `BumpAllocator` in Limine RAM
At boot, `_start` scans the Limine physical memory map for a `USABLE` region above `1 MiB` (`phys=0x100000`) and maps `512 KiB` through Limine's HHDM (`0xffff800000100000`). Allocations are strictly $O(1)$ with checked alignment rounding and automatic arena reset when `active_allocations` returns to zero.

### 1.8 PIT Frequency Selection (50 Hz / 20 ms per Tick)
During bare-metal testing at 100 Hz (10 ms/tick), verbose COM1 `TRACE|` output inside the `Q = 1` boundary test exceeded 10 ms under QEMU TCG port-I/O emulation, causing classic **interrupt livelock**. Selecting **50 Hz** (`divisor = 23863`, 20 ms/tick) plus leveraging the 16550A's **16-byte hardware TX FIFO** keeps ISR overhead well below one tick period even at `Q = 1`.

---

## 2. `unsafe` Rust Justification Policy (CA-6 Section 26)

Every `unsafe` block in Utkarsh Micro-OS is minimal, isolated behind safe abstractions, and documented with explicit invariants:

| Location | Reason for `unsafe` | Invariant & Safety Guarantee | Validation Evidence |
|---|---|---|---|
| `src/sync/spinlock.rs` (`UnsafeCell` / `Sync` / `Send`, `pushfq; pop; cli`, `sti`) | Interior mutability for lock-protected data; Ring-0 interrupt flag control | Atomic `Acquire`/`Release` lock guarantees exclusive `&mut T`; `IrqSpinLockGuard::drop` unlocks before restoring `IF`; `asm!` omits `nomem`/`preserves_flags`. | `tests/sync_tests.rs` (multi-threaded) + QEMU TC4 (`1200/1200` counter integrity). |
| `src/kernel/arch.rs` (`inb`, `outb`, `outl`, `cli`, `sti`, `hlt`, `rdtsc`) | Privileged x86_64 hardware I/O and CPU control instructions | Executed only in Ring-0 kernel mode against documented PC/QEMU ports (`0x3F8`, `0x20/0x21`, `0xA0/0xA1`, `0x40/0x43`, `0x80`, `0xF4`). | Verified by live COM1 output, PIC remapping, PIT ticks, and QEMU exit code `33`. |
| `src/kernel/gdt.rs` (`lgdt`, `retfq`, `ltr`) | Installing CPU segment descriptors and 64-bit TSS | Called once during early single-core boot with `IF = 0`; `GDT`, `TSS`, and `DOUBLE_FAULT_STACK` have `'static` lifetime and 16-byte alignment. | Verified in QEMU BIOS & UEFI boots + `#BP` exception handling. |
| `src/kernel/idt.rs` (`lidt`, naked stubs, `cr2`) | Installing 256-entry IDT and ABI-aligned interrupt entry wrappers | Naked stubs push 9 caller-saved GPRs (`5+9=14` qwords -> 16B aligned before `call`), restore symmetrically, and return via `iretq`. | Verified by `int3` `#BP` handler + 300+ live PIT `IRQ0` ticks. |
| `src/task/context.rs` (`init_for_stack`, `switch_context`) | Preparing raw stack frame and switching CPU register context | Stack bounds & 16B alignment validated; `switch_context` called ONLY with `IF = 0` and zero spinlocks held; pointers belong to `'static` TCBs. | `tests/task_tests.rs` ABI alignment check + 180+ real QEMU task switches. |
| `src/memory/bump.rs` (`init`, `alloc_stack`, `GlobalAlloc`) | Managing raw kernel heap pointers and zeroing newly allocated stacks | Checked arithmetic prevents overflow; Limine guarantees `USABLE` HHDM RAM is mapped and writable; `IrqSpinLock` serializes access. | `tests/memory_tests.rs` + QEMU TC4/TC5 heap telemetry & OOM rejection. |
| `src/drivers/framebuffer.rs` (`write_volatile`) | Writing 32-bpp pixels to MMIO linear framebuffer | Every pixel coordinate is bounds-checked against `width`/`height` and `bpp == 32` provided by Limine. | Verified on Limine `1024x768 @ 32bpp` framebuffer in QEMU. |
| `src/main.rs` (`_start`, `FALLBACK_HEAP`) | Linker entry symbol and Limine request section placement | `_start` runs once as kernel entry; fallback static heap accessed only once during single-core init. | Verified by clean Limine ELF64 loading in QEMU BIOS and UEFI. |

---

## 3. Linux vs Utkarsh Micro-OS Architectural Comparison (CA-6 Section 20)

| OS Concept | Production Linux (x86_64) | Utkarsh Micro-OS (Educational) |
|---|---|---|
| **Task / Process** | `task_struct` (~KB metadata, PID namespaces, signals, Ring-3 address spaces, FPU state) | Compact `TaskControlBlock` (`TaskId`, 5 states, 7 callee-saved regs, 16 KiB Ring-0 stack, EWMA metrics) |
| **CPU Scheduler** | EEVDF (formerly CFS) using red-black trees, virtual runtime (`vruntime`), SMP load balancing | Single-core FIFO `ReadyQueue` + Round Robin with Load- & Behavior-Adaptive Dynamic Quantum |
| **Timer Hardware** | Local APIC timer / HPET / TSC-deadline tickless (`NO_HZ`) high-resolution timers | Legacy Intel 8254 PIT Channel 0 (50 Hz periodic Mode 3) via dual 8259A PIC |
| **Synchronization** | Ticket/queued spinlocks (`qspinlock`), futexes, RCU, sleeping mutexes, lockdep | Atomic test-and-set `SpinLock` + `IrqSpinLock` (`cli`/`sti`) with contention counters |
| **Memory Allocation** | Multi-level paging, Buddy frame allocator, SLUB slab allocator, demand paging, swap | Alignment-aware `BumpAllocator` over 512 KiB Limine HHDM RAM with zero-active arena reset |
| **I/O & Diagnostics** | VFS, `printk` ring buffer, TTY/DRM/KMS drivers, `ftrace` / `perf` | 16550A COM1 UART (16B FIFO) + Limine framebuffer console + `TRACE|` pipe stream |
| **Security / Isolation** | Ring 0/3 privilege separation, SMEP/SMAP, KASLR, seccomp, cgroups | Ring-0 kernel-only tasks (trust boundary documented as a limitation) |
