/* ABANTO-KERNEL (AK) V9.0 — RISC-V 64 Linker Script (Wave 1 Target Template)
 * Status: LAYOUT TEMPLATE — Kernel ELF binary entry linking begins in Wave 2 / Phase 2.
 * Default physical load base (0x80200000) matches OpenSBI S-mode payload conventions on RV64 virt.
 */

OUTPUT_FORMAT(elf64-littleriscv)
OUTPUT_ARCH(riscv)
ENTRY(abanto_kernel_entry)

KERNEL_VIRT_BASE = 0xFFFFFFC000000000;
KERNEL_PHYS_BASE = 0x80200000;

SECTIONS
{
    . = KERNEL_VIRT_BASE + KERNEL_PHYS_BASE;

    .text ALIGN(4K) : AT(ADDR(.text) - KERNEL_VIRT_BASE)
    {
        *(.text.boot)
        *(.text .text.*)
    }

    .rodata ALIGN(4K) : AT(ADDR(.rodata) - KERNEL_VIRT_BASE)
    {
        *(.rodata .rodata.*)
    }

    .data ALIGN(4K) : AT(ADDR(.data) - KERNEL_VIRT_BASE)
    {
        *(.data .data.*)
    }

    .bss ALIGN(4K) : AT(ADDR(.bss) - KERNEL_VIRT_BASE)
    {
        __auk_bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        __auk_bss_end = .;
    }

    /DISCARD/ :
    {
        *(.eh_frame)
        *(.note.*)
        *(.comment)
    }
}
