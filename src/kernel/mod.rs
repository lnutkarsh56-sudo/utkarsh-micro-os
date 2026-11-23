//! Core kernel infrastructure (architecture primitives, GDT/TSS, IDT, logging,
//! preemptive runtime, and integrated CA-6 demonstration suite).

pub mod arch;
pub mod log;

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub mod demo;
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub mod gdt;
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub mod idt;
#[cfg(all(target_os = "none", target_arch = "x86_64"))]
pub mod runtime;
