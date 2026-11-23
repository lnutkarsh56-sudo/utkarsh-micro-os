//! Hardware device drivers for Utkarsh Micro-OS (COM1 UART, 8259A PIC,
//! Limine Framebuffer console, and QEMU ISA debug exit device).

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub mod framebuffer;
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub mod pic;
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub mod qemu_exit;
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub mod serial;
