//! Dual 8259A Programmable Interrupt Controller (PIC) driver.
//!
//! Remaps legacy hardware IRQs 0–15 away from CPU exception vectors 0–31 to
//! IDT vectors `32..=47` so hardware timer IRQ0 arrives cleanly at vector `32`.

use crate::kernel::arch::{inb, io_wait, outb};

/// IDT vector offset for Master PIC (IRQs 0..=7 -> vectors 32..=39).
pub const PIC1_OFFSET: u8 = 32;
/// IDT vector offset for Slave PIC (IRQs 8..=15 -> vectors 40..=47).
pub const PIC2_OFFSET: u8 = 40;

const PIC1_CMD: u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_CMD: u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;

const ICW1_INIT: u8 = 0x10;
const ICW1_ICW4: u8 = 0x01;
const ICW4_8086: u8 = 0x01;
const PIC_EOI: u8 = 0x20;

/// Remaps Master and Slave 8259A PICs to vectors `32..=47` and masks all IRQs
/// initially until specific drivers unmask their line.
pub fn init_and_remap() {
    // SAFETY: Standard PC/QEMU 8259A PIC initialization sequence (ICW1–ICW4)
    // executed in Ring-0 with interrupts disabled.
    unsafe {
        // Start initialization sequence in cascade mode
        outb(PIC1_CMD, ICW1_INIT | ICW1_ICW4);
        io_wait();
        outb(PIC2_CMD, ICW1_INIT | ICW1_ICW4);
        io_wait();

        // ICW2: Set vector offsets
        outb(PIC1_DATA, PIC1_OFFSET);
        io_wait();
        outb(PIC2_DATA, PIC2_OFFSET);
        io_wait();

        // ICW3: Tell Master PIC there is a Slave PIC at IRQ2 (0000 0100)
        outb(PIC1_DATA, 0x04);
        io_wait();
        // Tell Slave PIC its cascade identity (2)
        outb(PIC2_DATA, 0x02);
        io_wait();

        // ICW4: 8086/88 mode
        outb(PIC1_DATA, ICW4_8086);
        io_wait();
        outb(PIC2_DATA, ICW4_8086);
        io_wait();

        // Mask all IRQs initially (0xFF = all disabled)
        outb(PIC1_DATA, 0xFF);
        outb(PIC2_DATA, 0xFF);
    }
}

/// Unmasks a single IRQ line (`0..=15`) so the PIC delivers it to the CPU.
pub fn unmask_irq(irq: u8) {
    // SAFETY: Modifies the 8259A interrupt mask register for the selected IRQ.
    unsafe {
        if irq < 8 {
            let mask = inb(PIC1_DATA) & !(1 << irq);
            outb(PIC1_DATA, mask);
        } else if irq < 16 {
            let mask = inb(PIC2_DATA) & !(1 << (irq - 8));
            outb(PIC2_DATA, mask);
            // Also ensure cascade line IRQ2 is unmasked on Master PIC
            let m1 = inb(PIC1_DATA) & !(1 << 2);
            outb(PIC1_DATA, m1);
        }
    }
}

/// Masks (disables) a single IRQ line (`0..=15`).
pub fn mask_irq(irq: u8) {
    // SAFETY: Modifies the 8259A interrupt mask register for the selected IRQ.
    unsafe {
        if irq < 8 {
            let mask = inb(PIC1_DATA) | (1 << irq);
            outb(PIC1_DATA, mask);
        } else if irq < 16 {
            let mask = inb(PIC2_DATA) | (1 << (irq - 8));
            outb(PIC2_DATA, mask);
        }
    }
}

/// Sends End-Of-Interrupt (EOI) to the PIC(s) for `irq`.
#[inline]
pub fn end_of_interrupt(irq: u8) {
    // SAFETY: Sending EOI notifies the 8259A PIC that the current IRQ has been
    // acknowledged so subsequent interrupts can be delivered.
    unsafe {
        if irq >= 8 {
            outb(PIC2_CMD, PIC_EOI);
        }
        outb(PIC1_CMD, PIC_EOI);
    }
}
