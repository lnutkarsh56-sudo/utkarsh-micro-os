# Utkarsh Micro-OS — System Limitations & Honest Scope Boundaries

In accordance with CA-6 engineering integrity guidelines, every limitation of the current educational implementation is stated explicitly below without claiming unimplemented capabilities.

1. **Single-Core (Uniprocessor) Execution Only:**
   - The kernel runs on the Bootstrap Processor (BSP) only and does not bring up Application Processors (APs) via SMP/ACPI/APIC. Consequently, `IrqSpinLock` guarantees zero single-core contention (`contended = 0` in TC4) by disabling interrupts; true multi-core contention is validated in our host-side multi-threaded tests (`tests/sync_tests.rs`).

2. **Ring-0 Kernel-Only Tasks (No User-Space Isolation or Syscalls):**
   - All tasks execute in Ring-0 kernel privilege sharing Limine's higher-half kernel page tables. There is no Ring-3 user mode, no per-process CR3 address-space isolation, no `syscall`/`sysret` boundary, and no memory protection between faulty tasks.

3. **Bump Allocator Reclamation Limitation:**
   - `BumpAllocator` delivers deterministic $O(1)$ allocation and tracks exact usage statistics, but cannot individually reclaim freed interior blocks while other allocations remain active. Memory is only reclaimed once `active_allocations` drops to `0` (or on explicit `force_reset()` between isolated experiments). Long-running dynamic workloads would require a free-list or slab allocator.

4. **Static Fixed-Capacity Kernel Task Table (`MAX_TASKS = 16`):**
   - The task table and circular `ReadyQueue` hold at most `16` concurrent tasks to avoid heap allocation inside the scheduler hot path. Spawning a 17th active task safely returns `Err(SchedulerError::Task(TaskError::TaskTableFull))`.

5. **Legacy 8259A PIC & 8254 PIT Instead of Local APIC / HPET:**
   - Uses legacy PC/QEMU 8259A PIC and 8254 PIT Channel 0 at 50 Hz (20 ms/tick) for clarity and beginner transparency rather than x2APIC/IOAPIC and TSC-deadline timers.

6. **Synchronous Serial Trace Output Inside `IRQ0` Preemption Path:**
   - Emitting `TRACE|PREEMPT|...` over COM1 inside `on_pit_irq0()` makes scheduling directly observable, but adds millisecond-scale port-I/O latency under QEMU TCG emulation. This limits practical tick frequency to ~50 Hz for `Q = 1` boundary testing; production kernels use lock-free in-memory ring buffers (`ftrace`) drained asynchronously outside ISR context.

7. **No Persistent Storage, Filesystem, or Interactive Shell Driver:**
   - No PS/2 keyboard IRQ1 shell, disk driver (AHCI/NVMe), or filesystem is implemented; execution runs the controlled CA-6 verification suite and reports results over COM1 and the Limine framebuffer.

8. **Companion Hugging Face Space Is a Simulator, Not the Kernel:**
   - The `hf-space/` Gradio app runs Python in a web container to help visualize scheduling behavior interactively; it is explicitly separated from and never conflated with the real bare-metal Rust kernel.
