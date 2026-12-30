/* ABANTO-KERNEL (AK) V9.0 — AArch64 Linker Script (Wave 1 Target Template)
 * Status: LAYOUT TEMPLATE — Kernel ELF binary entry linking begins in Wave 2 / Phase 2.
 * Uses 64 KiB section alignment so one layout remains valid across VMSAv8 4K, 16K, and 64K granules.
 */

OUTPUT_FORMAT(elf64-littleaarch64)
OUTPUT_ARCH(aarch64)
ENTRY(abanto_kernel_entry)

KERNEL_VIRT_BASE = 0xFFFF000000000000;
KERNEL_PHYS_BASE = 0x40080000;

SECTIONS
{
    . = KERNEL_VIRT_BASE + KERNEL_PHYS_BASE;

    .text ALIGN(64K) : AT(ADDR(.text) - KERNEL_VIRT_BASE)
    {
        *(.text.boot)
        *(.text .text.*)
    }

    .rodata ALIGN(64K) : AT(ADDR(.rodata) - KERNEL_VIRT_BASE)
    {
        *(.rodata .rodata.*)
    }

    .data ALIGN(64K) : AT(ADDR(.data) - KERNEL_VIRT_BASE)
    {
        *(.data .data.*)
    }

    .bss ALIGN(64K) : AT(ADDR(.bss) - KERNEL_VIRT_BASE)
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
