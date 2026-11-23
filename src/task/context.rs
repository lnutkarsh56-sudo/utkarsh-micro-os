//! Low-level x86_64 callee-saved execution context and hardware context switch.
//!
//! Under the System V AMD64 ABI, a callee must preserve `r15, r14, r13, r12,
//! rbx, rbp, rsp`. Saving and restoring these seven registers plus executing
//! `ret` switches the CPU cleanly between two kernel task stacks.

use crate::task::tcb::TaskError;

/// Callee-saved x86_64 registers defining a suspended kernel task's CPU context.
///
/// Field offsets MUST match the inline assembly in [`switch_context`]:
/// `r15=0, r14=8, r13=16, r12=24, rbx=32, rbp=40, rsp=48`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TaskContext {
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub rbx: u64,
    pub rbp: u64,
    pub rsp: u64,
}

impl TaskContext {
    /// Creates an empty zeroed context.
    pub const fn empty() -> Self {
        Self {
            r15: 0,
            r14: 0,
            r13: 0,
            r12: 0,
            rbx: 0,
            rbp: 0,
            rsp: 0,
        }
    }

    /// Initializes a new task's stack frame so the first [`switch_context`]
    /// `ret` instruction jumps directly into `trampoline_addr` with proper
    /// 16-byte System V AMD64 stack alignment (`rsp % 16 == 8` on function entry).
    ///
    /// # Safety
    /// Caller must guarantee that `[stack_base, stack_base + stack_size)` is
    /// valid, writable memory dedicated exclusively to this task.
    pub unsafe fn init_for_stack(
        stack_base: usize,
        stack_size: usize,
        trampoline_addr: usize,
    ) -> Result<Self, TaskError> {
        if stack_base == 0 || stack_size < 64 {
            return Err(TaskError::InvalidStack);
        }
        let stack_end = stack_base
            .checked_add(stack_size)
            .ok_or(TaskError::InvalidStack)?;
        // Align stack top down to 16-byte boundary.
        let aligned_top = stack_end & !0xF;
        if aligned_top < stack_base + 32 {
            return Err(TaskError::InvalidStack);
        }

        // Write sentinel return address (0) at `aligned_top - 8` and the
        // trampoline entry address at `aligned_top - 16`.
        // When `switch_context` executes `ret`, RSP advances from `aligned_top - 16`
        // to `aligned_top - 8` (satisfying `RSP % 16 == 8` required by SysV AMD64 ABI).
        let sentinel_slot = (aligned_top - 8) as *mut u64;
        let entry_slot = (aligned_top - 16) as *mut u64;

        // SAFETY: Both slots lie inside `[stack_base, stack_base + stack_size)`
        // and are 8-byte aligned.
        sentinel_slot.write(0);
        entry_slot.write(trampoline_addr as u64);

        Ok(Self {
            r15: 0,
            r14: 0,
            r13: 0,
            r12: 0,
            rbx: 0,
            rbp: 0,
            rsp: entry_slot as u64,
        })
    }
}

/// Switches CPU execution from `old` context to `new` context.
///
/// # Safety
/// - `old` must point to a valid, writable [`TaskContext`].
/// - `new` must point to a valid [`TaskContext`] initialized either by a previous
///   [`switch_context`] call or by [`TaskContext::init_for_stack`].
/// - Interrupts MUST be disabled (`IF = 0`) and NO spinlock may be held across
///   this call, preventing deadlocks or nested interrupt corruption.
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
#[unsafe(naked)]
pub unsafe extern "C" fn switch_context(old: *mut TaskContext, new: *const TaskContext) {
    core::arch::naked_asm!(
        // Save callee-saved registers of the outgoing task into `*old` (rdi)
        "mov [rdi + 0], r15",
        "mov [rdi + 8], r14",
        "mov [rdi + 16], r13",
        "mov [rdi + 24], r12",
        "mov [rdi + 32], rbx",
        "mov [rdi + 40], rbp",
        "mov [rdi + 48], rsp",
        // Restore callee-saved registers of the incoming task from `*new` (rsi)
        "mov r15, [rsi + 0]",
        "mov r14, [rsi + 8]",
        "mov r13, [rsi + 16]",
        "mov r12, [rsi + 24]",
        "mov rbx, [rsi + 32]",
        "mov rbp, [rsi + 40]",
        "mov rsp, [rsi + 48]",
        // Jump to the return address at the top of the incoming task's stack
        "ret",
    );
}
