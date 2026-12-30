/* ABANTO-KERNEL (AK) V9.0 — RISC-V 64 Higher-Half Linker Script (Strict W^X PHDRS)
 * Canonical layout for `abanto-kernel.akb` (AKB8 · Ring-0 · RISC-V 64).
 * Physical load base (0x80200000) matches OpenSBI S-mode payload entry conventions.
 */

OUTPUT_FORMAT(elf64-littleriscv)
OUTPUT_ARCH(riscv)
ENTRY(abanto_kernel_entry)

KERNEL_VIRT_BASE = 0xFFFFFFC000000000;
KERNEL_PHYS_BASE = 0x80200000;
BOOT_STACK_SIZE  = 65536;

PHDRS
{
    abanto_boot   PT_LOAD FLAGS(5); /* PF_R | PF_X (OpenSBI S-mode physical entry & Sv39 setup) */
    abanto_text   PT_LOAD FLAGS(5); /* PF_R | PF_X (strict W^X higher-half code) */
    abanto_rodata PT_LOAD FLAGS(4); /* PF_R */
    abanto_data   PT_LOAD FLAGS(6); /* PF_R | PF_W */
}

SECTIONS
{
    . = KERNEL_PHYS_BASE;

    .text.boot ALIGN(4K) : AT(ADDR(.text.boot))
    {
        __abanto_boot_start = .;
        KEEP(*(.text.boot))
        __abanto_boot_end = .;
    } :abanto_boot

    . = KERNEL_VIRT_BASE + KERNEL_PHYS_BASE + 4K;

    __abanto_kernel_start = .;

    .text ALIGN(4K) : AT(ADDR(.text) - KERNEL_VIRT_BASE)
    {
        __abanto_text_start = .;
        *(.text .text.*)
        __abanto_text_end = .;
    } :abanto_text

    .abanto.env8 ALIGN(8) : AT(ADDR(.abanto.env8) - KERNEL_VIRT_BASE)
    {
        __abanto_env8_start = .;
        KEEP(*(.abanto.env8))
        __abanto_env8_end = .;
    } :abanto_rodata

    .rodata ALIGN(4K) : AT(ADDR(.rodata) - KERNEL_VIRT_BASE)
    {
        __abanto_rodata_start = .;
        *(.rodata .rodata.*)
        __abanto_rodata_end = .;
    } :abanto_rodata

    .data ALIGN(4K) : AT(ADDR(.data) - KERNEL_VIRT_BASE)
    {
        __abanto_data_start = .;
        *(.data .data.*)
        __abanto_data_end = .;
    } :abanto_data

    .bss ALIGN(4K) (NOLOAD) : AT(ADDR(.bss) - KERNEL_VIRT_BASE)
    {
        __abanto_bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        __abanto_bss_end = .;
    } :abanto_data

    __abanto_bss_phys_start = __abanto_bss_start - KERNEL_VIRT_BASE;
    __abanto_bss_phys_end   = __abanto_bss_end - KERNEL_VIRT_BASE;

    .abanto.boot_stack ALIGN(16) (NOLOAD) : AT(ADDR(.abanto.boot_stack) - KERNEL_VIRT_BASE)
    {
        __abanto_stack_bottom = .;
        . += BOOT_STACK_SIZE;
        __abanto_stack_top = .;
    } :abanto_data

    .abanto.boot_pt ALIGN(4K) (NOLOAD) : AT(ADDR(.abanto.boot_pt) - KERNEL_VIRT_BASE)
    {
        __abanto_boot_pt_start = .;
        . += 4096;
        __abanto_boot_pt_end = .;
    } :abanto_data

    __abanto_boot_pt_phys = __abanto_boot_pt_start - KERNEL_VIRT_BASE;

    __abanto_kernel_end = ALIGN(4K);

    /DISCARD/ :
    {
        *(.eh_frame)
        *(.note.*)
        *(.comment)
    }
}
