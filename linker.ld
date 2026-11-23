/* Linker script for Utkarsh Micro-OS (x86_64 higher-half kernel for Limine v8+) */

OUTPUT_FORMAT(elf64-x86-64)
OUTPUT_ARCH(i386:x86-64)
ENTRY(_start)

PHDRS
{
    limine_requests PT_LOAD;
    text            PT_LOAD;
    rodata          PT_LOAD;
    data            PT_LOAD;
}

SECTIONS
{
    /* Higher-half kernel base address required by x86_64 kernel code model */
    . = 0xffffffff80000000;

    /* Limine bootloader request markers and requests */
    .limine_requests : {
        KEEP(*(.requests_start_marker))
        KEEP(*(.limine_requests_start))
        KEEP(*(.requests))
        KEEP(*(.limine_requests))
        KEEP(*(.requests_end_marker))
        KEEP(*(.limine_requests_end))
    } :limine_requests

    . = ALIGN(CONSTANT(MAXPAGESIZE));

    .text : {
        *(.text .text.*)
    } :text

    . = ALIGN(CONSTANT(MAXPAGESIZE));

    .rodata : {
        *(.rodata .rodata.*)
    } :rodata

    . = ALIGN(CONSTANT(MAXPAGESIZE));

    .data : {
        *(.data .data.*)
    } :data

    .bss : {
        *(.bss .bss.*)
        *(COMMON)
    } :data

    /DISCARD/ : {
        *(.eh_frame*)
        *(.note .note.*)
    }
}
