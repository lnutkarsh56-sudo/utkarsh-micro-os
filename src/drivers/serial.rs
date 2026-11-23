//! 16550 UART serial port driver (COM1 at I/O base `0x3F8`).
//!
//! Provides deterministic kernel console output and machine-parseable `TRACE|`
//! logs captured directly by QEMU (`-serial stdio`).

use core::fmt;

use crate::kernel::arch::{inb, outb};
use crate::sync::IrqSpinLock;

const COM1_PORT: u16 = 0x3F8;

/// 16550 UART controller state.
pub struct SerialPort {
    base: u16,
    initialized: bool,
}

impl SerialPort {
    pub const fn new(base: u16) -> Self {
        Self {
            base,
            initialized: false,
        }
    }

    /// Initializes the 16550 UART to 115200 baud, 8N1, FIFO enabled.
    pub fn init(&mut self) {
        // SAFETY: Standard PC/QEMU COM1 UART registers at `0x3F8..=0x3FD`.
        unsafe {
            outb(self.base + 1, 0x00); // Disable UART interrupts
            outb(self.base + 3, 0x80); // Enable DLAB (set baud rate divisor)
            outb(self.base + 0, 0x01); // Divisor lo byte (1 -> 115200 baud)
            outb(self.base + 1, 0x00); // Divisor hi byte
            outb(self.base + 3, 0x03); // 8 bits, no parity, one stop bit (8N1)
            outb(self.base + 2, 0xC7); // Enable FIFO, clear them, 14-byte threshold
            outb(self.base + 4, 0x0B); // IRQs enabled, RTS/DSR set
        }
        self.initialized = true;
    }

    #[inline]
    fn is_transmit_empty(&self) -> bool {
        // SAFETY: Reading COM1 Line Status Register (base + 5) has no side effects.
        unsafe { (inb(self.base + 5) & 0x20) != 0 }
    }

    /// Writes a single byte to COM1, spinning briefly until the TX holding register is ready.
    pub fn write_byte(&self, byte: u8) {
        if !self.initialized {
            return;
        }
        while !self.is_transmit_empty() {
            core::hint::spin_loop();
        }
        // SAFETY: Writing to COM1 TX buffer (base + 0) after confirming THRE bit is set.
        unsafe { outb(self.base, byte) };
    }

    /// Writes a UTF-8 string to COM1 using the 16-byte 16550 hardware TX FIFO
    /// to reduce I/O port polling overhead inside interrupt handlers.
    pub fn write_str_raw(&self, s: &str) {
        if !self.initialized {
            return;
        }
        let mut fifo_used: usize = 0;
        for b in s.bytes() {
            if b == b'\n' {
                self.write_byte_fifo(b'\r', &mut fifo_used);
            }
            self.write_byte_fifo(b, &mut fifo_used);
        }
    }

    #[inline]
    fn write_byte_fifo(&self, byte: u8, fifo_used: &mut usize) {
        if *fifo_used == 0 || *fifo_used >= 16 {
            while !self.is_transmit_empty() {
                core::hint::spin_loop();
            }
            *fifo_used = 0;
        }
        // SAFETY: Writing to COM1 TX FIFO (base + 0) after verifying THRE is empty
        // guarantees room for up to 16 bytes in the 16550A FIFO.
        unsafe { outb(self.base, byte) };
        *fifo_used += 1;
    }
}

impl fmt::Write for SerialPort {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.write_str_raw(s);
        Ok(())
    }
}

/// Global interrupt-safe COM1 serial port.
pub static COM1: IrqSpinLock<SerialPort> = IrqSpinLock::new(SerialPort::new(COM1_PORT));

/// Initializes global COM1 serial output.
pub fn init() {
    COM1.lock().init();
}

/// Writes formatted arguments to COM1 under `IrqSpinLock`.
pub fn write_fmt(args: fmt::Arguments<'_>) {
    use core::fmt::Write;
    let mut serial = COM1.lock();
    let _ = serial.write_fmt(args);
}
