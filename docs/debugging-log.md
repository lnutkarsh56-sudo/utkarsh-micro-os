# Utkarsh Micro-OS — Kernel Debugging Log

Every entry below documents an **actual** compilation, host-test, or bare-metal QEMU kernel failure encountered during incremental development, following CA-6 Section 21's systematic debugging loop:

> **Observe → Localize → Hypothesize → Instrument → Modify → Test → Reproduce**

---

## Issue #1 — Rust Borrow Checker Conflict (`E0503`) in `Scheduler::dispatch_next`

- **Observe:** First bare-metal compile (`cargo build --target x86_64-unknown-none`) failed with `error[E0503]: cannot use self.quantum_adjustments because it was mutably borrowed` at `src/scheduler/engine.rs:357`.
- **Localize:** Inside `dispatch_next()`, `let tcb = self.get_task_mut(next_id)?;` held a mutable borrow of `*self` while attempting to execute `self.quantum_adjustments += 1;`.
- **Hypothesize:** Narrowing the lexical scope of `tcb` so the `&mut TaskControlBlock` borrow ends before updating `self.quantum_adjustments` satisfies Rust's aliasing rules without extra copying or `unsafe`.
- **Modify:** Scoped the TCB mutation inside a block returning `let quantum_changed: bool`, then incremented `self.quantum_adjustments` immediately after the block. Also re-exported `KERNEL_ALLOCATOR` in `src/memory/mod.rs` (fixing `E0432`) and wrapped `&raw mut FALLBACK_HEAP.0` in `unsafe` in `src/main.rs` (fixing `E0133`).
- **Test & Reproduce:** Bare-metal `cargo build --target x86_64-unknown-none` succeeded with **0 errors and 0 warnings**.

---

## Issue #2 — `IrqSpinLock` Inline Assembly `nomem` / `preserves_flags` Mis-annotation

- **Observe:** During code audit after the first QEMU boot timed out at `30s` inside `TC4_STRESS_SYNC`, `save_and_disable_irq()` in `src/sync/spinlock.rs` and `interrupts_enabled()` in `src/kernel/arch.rs` were found specifying `options(nomem, preserves_flags)` on `pushfq; pop {0}; cli`.
- **Localize:** `src/sync/spinlock.rs:212` and `src/kernel/arch.rs:83`.
- **Hypothesize:** `pushfq` and `pop` physically push/pop on the kernel stack (memory access) and `cli` explicitly mutates bit 9 (`IF`) of `RFLAGS`. Marking the block `nomem, preserves_flags` violates Rust inline-assembly contracts and allows LLVM (`opt-level = 1`) to reorder or hoist interrupt masking across critical sections.
- **Modify:** Removed `nomem` and `preserves_flags` from `save_and_disable_irq()`, and removed `nomem` from `interrupts_enabled()`.
- **Test & Reproduce:** Rebuilt kernel ISO and ran QEMU `TC4_STRESS_SYNC`; all 6 tasks completed cleanly with `1200 / 1200` locked counter updates and zero hangs.

---

## Issue #3 — Interrupt Livelock & Tick-Edge Missed Progress at Boundary `Q = 1` (100 Hz PIT)

- **Observe:** On the initial 100 Hz PIT QEMU boot (`traces/qemu_boot_run1.log` v1), `TC1`, `TC2A`, and `TC2B` passed cleanly, but `TC3_BOUNDARY_Q1` (2 tasks with `target_ticks = 5` at `Q = 1`) consumed **264 ticks** (`T1=129, T2=135`) and caused QEMU to hit the 30-second timeout right as `TC4` started.
- **Localize:** Two compounding root causes in `src/kernel/runtime.rs` (`on_pit_irq0`), `src/drivers/serial.rs`, and `src/kernel/demo.rs` (`burn_pit_ticks`):
  1. **ISR Execution Time > Timer Period (`100 Hz = 10 ms`):** Each `TRACE|PREEMPT|...` log line was ~135 bytes transmitted byte-by-byte over COM1 (`inb(0x3FD)` + `outb(0x3F8)` = ~270 I/O port traps under QEMU TCG software emulation). At `Q = 1`, preemption happened on *every* tick, and sending `pic::end_of_interrupt(0)` *before* the serial write allowed the next 10 ms PIT tick to latch before `iretq`, immediately re-entering `on_pit_irq0` before the resumed task could execute meaningful loop iterations (**classic interrupt livelock**).
  2. **Global-Clock Edge Polling:** `burn_pit_ticks` polled `SYSTEM_CLOCK.now() != last_tick`, which loses edges whenever a task is preempted right on a tick boundary.
- **Hypothesize:**
  1. Maintaining a lock-free per-task `TASK_CPU_TICKS: [AtomicU64; 16]` counter updated inside `on_pit_irq0()` allows tasks to track exact accrued CPU ticks without disabling interrupts or missing tick edges.
  2. Sending `pic::end_of_interrupt(0)` right before `switch_context`, exploiting the 16550A's **16-byte hardware TX FIFO** (`write_byte_fifo`), and tuning PIT frequency to **50 Hz** (`20 ms/tick`, `divisor = 23863`) gives comfortable ISR headroom even at `Q = 1`.
- **Modify:** Implemented `TASK_CPU_TICKS`, FIFO-batched COM1 transmission, late PIC EOI before `switch_context`, and `PIT_TARGET_HZ = 50`.
- **Test & Reproduce:** Both BIOS QEMU boots (`Run 1` and `Run 2`) and the UEFI OVMF boot completed **all TC1–TC5 tests cleanly in ~6.5 seconds** with exit status `33` (`QemuExitCode::Success`). Notably, `TC3_BOUNDARY_Q1` still visibly demonstrates the high switching overhead of `Q = 1` (`88` switches vs `8` switches in `TC1`) without livelocking!

---

## Issue #4 — Host `cargo test` Attempted to Compile `#![no_main]` Kernel Binary

- **Observe:** Running `cargo test` on Ubuntu 22.04 WSL failed with 17 errors because Cargo tried to compile `src/main.rs` (which imports `limine` and `#[cfg(target_os = "none")]` drivers) for the Linux host target `x86_64-unknown-linux-gnu`.
- **Localize:** `Cargo.toml` declared `[[bin]] name = "utkarsh-micro-os"` unconditionally alongside `[lib]`.
- **Hypothesize:** Gating `[[bin]]` with `required-features = ["kernel"]` allows `cargo test` to run all host-side library and integration tests cleanly without touching the bare-metal entry binary, while `scripts/build_iso.sh` passes `--features kernel --target x86_64-unknown-none`.
- **Modify:** Added `[features] kernel = []` and `required-features = ["kernel"]` in `Cargo.toml`, updated `scripts/build_iso.sh`.
- **Test & Reproduce:** `cargo test` compiled and executed all **30 host-side tests** cleanly (`0` failures, `0` warnings).

---

## Issue #5 — Integer Fixed-Point Formatting Bug (`fairness=0.1000`)

- **Observe:** In `traces/qemu_boot_run1.log` (line 30), when `TC1` achieved perfect Jain's fairness (`jains_fairness_x1000 == 1000`), the log printed `fairness=0.1000` instead of `fairness=1.000`.
- **Localize:** `src/kernel/demo.rs:95` used format string `fairness=0.{:03}` assuming the value was strictly `< 1000`.
- **Modify:** Changed format string to `fairness={}.{:03}` with `(s.jains_fairness_x1000 / 1000, s.jains_fairness_x1000 % 1000)`.
- **Test & Reproduce:** Verified `fairness=1.000` in both Run 1 and Run 2 logs.

---

## Issue #6 — Host Test Loop Underflow & Matplotlib 3.5 Style Compatibility

- **Observe:**
  1. `dynamic_rr_reduces_context_switches_on_low_load_cpu_workload_vs_static_rr` panicked with subtraction underflow when a task hit `rem == 0` on the exact tick it was preempted and later got re-dispatched.
  2. `scripts/analyze_traces.py` failed on Ubuntu 22.04's Matplotlib 3.5.1 with `OSError: 'seaborn-v0_8-whitegrid' not found` (that style name was introduced in Matplotlib 3.6).
- **Modify:**
  1. Checked `if rem[idx] == 0 { terminate; continue; }` at the top of the host test loop (`tests/dynamic_quantum_tests.rs`).
  2. Added a graceful style fallback loop `("seaborn-v0_8-whitegrid", "seaborn-whitegrid", "ggplot")` in `scripts/analyze_traces.py`.
- **Test & Reproduce:** All 30 Rust host tests, 2 Python simulator tests, and all 4 Matplotlib PNG charts generated with exit code `0`.

---

## Issue #7 — Strict `clippy -D warnings` Audit & Framebuffer Font Glyph Defects

- **Observe:**
  1. Running `cargo clippy --tests` and `cargo clippy --target x86_64-unknown-none --features kernel --bin utkarsh-micro-os` surfaced 7 idiomatic Rust lint warnings (`identity_op`, `needless_range_loop`, `new_without_default`, `manual_slice_fill`, `manual_checked_ops`).
  2. Inspecting the real QEMU Limine framebuffer capture (`screenshots/qemu_boot_framebuffer.png`) revealed that `@`, `#`, and the UTF-8 em-dash `—` rendered as `?` / `???` in our minimal ASCII 8×8 bitmap font.
- **Modify:**
  1. Fixed all 7 clippy lints cleanly (`self.base`, slice iterator in `idt.rs`, `Default` impls on `KernelAllocator` and `ReadyQueue`, `.fill(None)`, and `.checked_div(...).unwrap_or(0)`).
  2. Added `@` and `#` bitmaps in `src/drivers/framebuffer.rs` and replaced UTF-8 em-dashes in `src/kernel/demo.rs` with plain ASCII `--`.
  3. Added `TC4A_UNSYNC_RACE` in `src/kernel/demo.rs` to reproduce a visible lost-update race (`observed=3 / expected=6`, `lost=3`) immediately before `IrqSpinLock`-protected `TC4B` (`1200/1200`).
- **Test & Reproduce:** Both host and bare-metal `cargo clippy ... -- -D warnings` passed with **0 warnings**, full clean rebuild + BIOS Run 1/Run 2 + UEFI OVMF passed (`exit 33`), and the recaptured `screenshots/qemu_boot_framebuffer.png` renders cleanly with zero missing glyphs.
