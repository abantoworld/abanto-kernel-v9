/* ABANTO-KERNEL (AK) V9.0 — AArch64 (ARM64) Higher-Half Linker Script (Strict W^X PHDRS)
 * Canonical layout for `abanto-kernel.akb` (AKB8 · Ring-0 · ARM64).
 * Uses 64 KiB section alignment so one layout remains valid across VMSAv8 4K/16K/64K granules.
 */

OUTPUT_FORMAT(elf64-littleaarch64)
OUTPUT_ARCH(aarch64)
ENTRY(abanto_kernel_entry)

KERNEL_VIRT_BASE = 0xFFFF000000000000;
KERNEL_PHYS_BASE = 0x40080000;
BOOT_STACK_SIZE  = 65536;

PHDRS
{
    abanto_boot   PT_LOAD FLAGS(5); /* PF_R | PF_X (physical early entry & MMU bootstrap) */
    abanto_text   PT_LOAD FLAGS(5); /* PF_R | PF_X (strict W^X higher-half code) */
    abanto_rodata PT_LOAD FLAGS(4); /* PF_R */
    abanto_data   PT_LOAD FLAGS(6); /* PF_R | PF_W */
}

SECTIONS
{
    . = KERNEL_PHYS_BASE;

    .text.boot ALIGN(64K) : AT(ADDR(.text.boot))
    {
        __abanto_boot_start = .;
        KEEP(*(.text.boot))
        __abanto_boot_end = .;
    } :abanto_boot

    . = KERNEL_VIRT_BASE + KERNEL_PHYS_BASE + 64K;

    __abanto_kernel_start = .;

    .text ALIGN(64K) : AT(ADDR(.text) - KERNEL_VIRT_BASE)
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

    .rodata ALIGN(64K) : AT(ADDR(.rodata) - KERNEL_VIRT_BASE)
    {
        __abanto_rodata_start = .;
        *(.rodata .rodata.*)
        __abanto_rodata_end = .;
    } :abanto_rodata

    .data ALIGN(64K) : AT(ADDR(.data) - KERNEL_VIRT_BASE)
    {
        __abanto_data_start = .;
        *(.data .data.*)
        __abanto_data_end = .;
    } :abanto_data

    .bss ALIGN(64K) (NOLOAD) : AT(ADDR(.bss) - KERNEL_VIRT_BASE)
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
        . += 16384;
        __abanto_boot_pt_end = .;
    } :abanto_data

    __abanto_boot_pt_phys = __abanto_boot_pt_start - KERNEL_VIRT_BASE;

    __abanto_kernel_end = ALIGN(64K);

    /DISCARD/ :
    {
        *(.eh_frame)
        *(.note.*)
        *(.comment)
    }
}
