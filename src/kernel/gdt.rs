//! x86_64 Global Descriptor Table (GDT) and Task State Segment (TSS).
//!
//! Configures clean 64-bit Ring-0 code (`0x08`) and data (`0x10`) segments plus
//! a 64-bit TSS (`0x18`) with a dedicated 16 KiB IST1 stack for Double Faults
//! (`#DF`) so kernel stack faults are caught cleanly instead of triple-faulting.

use core::mem::size_of;

pub const KERNEL_CODE_SELECTOR: u16 = 0x08;
pub const KERNEL_DATA_SELECTOR: u16 = 0x10;
pub const TSS_SELECTOR: u16 = 0x18;
pub const DOUBLE_FAULT_IST_INDEX: u8 = 1;

const DOUBLE_FAULT_STACK_SIZE: usize = 16 * 1024;

#[repr(align(16))]
struct AlignedStack([u8; DOUBLE_FAULT_STACK_SIZE]);

static mut DOUBLE_FAULT_STACK: AlignedStack = AlignedStack([0; DOUBLE_FAULT_STACK_SIZE]);

#[repr(C, packed)]
struct TaskStateSegment {
    reserved_1: u32,
    privilege_stack_table: [u64; 3],
    reserved_2: u64,
    interrupt_stack_table: [u64; 7],
    reserved_3: u64,
    reserved_4: u16,
    iomap_base: u16,
}

static mut TSS: TaskStateSegment = TaskStateSegment {
    reserved_1: 0,
    privilege_stack_table: [0; 3],
    reserved_2: 0,
    interrupt_stack_table: [0; 7],
    reserved_3: 0,
    reserved_4: 0,
    iomap_base: size_of::<TaskStateSegment>() as u16,
};

#[repr(C, align(16))]
struct GdtTable {
    entries: [u64; 5],
}

static mut GDT: GdtTable = GdtTable {
    entries: [
        0x0000_0000_0000_0000, // 0x00: Null descriptor
        0x00AF_9A00_0000_FFFF, // 0x08: 64-bit Ring-0 Code Segment (L=1, P=1, DPL=0)
        0x00CF_9200_0000_FFFF, // 0x10: Ring-0 Data Segment (P=1, DPL=0, W=1)
        0x0000_0000_0000_0000, // 0x18: TSS low 64 bits (populated at runtime)
        0x0000_0000_0000_0000, // 0x20: TSS high 64 bits (populated at runtime)
    ],
};

#[repr(C, packed)]
struct DescriptorTablePointer {
    limit: u16,
    base: u64,
}

/// Initializes the kernel GDT and TSS, loads GDTR, reloads segment registers,
/// and loads TR with the TSS selector.
pub fn init() {
    // SAFETY: Executed once during single-core early kernel boot with interrupts
    // disabled (`cli`). `DOUBLE_FAULT_STACK`, `TSS`, and `GDT` are `'static`.
    unsafe {
        let df_stack_start = (&raw const DOUBLE_FAULT_STACK.0) as usize;
        let df_stack_top = (df_stack_start + DOUBLE_FAULT_STACK_SIZE) as u64;
        TSS.interrupt_stack_table[0] = df_stack_top;

        let tss_base = (&raw const TSS) as u64;
        let tss_limit = (size_of::<TaskStateSegment>() - 1) as u64;

        let tss_low = (tss_limit & 0xFFFF)
            | ((tss_base & 0x00FF_FFFF) << 16)
            | (0x89u64 << 40) // Present=1, DPL=0, S=0, Type=9 (Available 64-bit TSS)
            | (((tss_limit >> 16) & 0xF) << 48)
            | (((tss_base >> 24) & 0xFF) << 56);
        let tss_high = (tss_base >> 32) & 0xFFFF_FFFF;

        GDT.entries[3] = tss_low;
        GDT.entries[4] = tss_high;

        let gdtr = DescriptorTablePointer {
            limit: (size_of::<GdtTable>() - 1) as u16,
            base: (&raw const GDT) as u64,
        };

        core::arch::asm!(
            "lgdt [{gdtr}]",
            "push {kcode}",
            "lea rax, [rip + 2f]",
            "push rax",
            "retfq",
            "2:",
            "mov ax, {kdata:x}",
            "mov ds, ax",
            "mov es, ax",
            "mov fs, ax",
            "mov gs, ax",
            "mov ss, ax",
            "ltr {tss:x}",
            gdtr = in(reg) &gdtr,
            kcode = const KERNEL_CODE_SELECTOR as u64,
            kdata = in(reg) KERNEL_DATA_SELECTOR,
            tss = in(reg) TSS_SELECTOR,
            out("rax") _,
            options(preserves_flags)
        );
    }
}
