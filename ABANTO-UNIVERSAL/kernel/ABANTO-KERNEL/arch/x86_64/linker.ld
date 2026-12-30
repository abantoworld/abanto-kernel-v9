/* ABANTO-KERNEL (AK) V9.0 — x86_64 Higher-Half Linker Script (Strict W^X PHDRS)
 * Canonical layout for `abanto-kernel.akb` (AKB8 · Ring-0 · x86_64).
 * Enforces separate R+X (.text), R (.rodata/.abanto.env8/.note.Xen), and R+W (.data/.bss/stack) segments.
 */

OUTPUT_FORMAT(elf64-x86-64)
OUTPUT_ARCH(i386:x86-64)
ENTRY(abanto_kernel_entry)

KERNEL_VIRT_BASE = 0xFFFFFFFF80000000;
KERNEL_PHYS_BASE = 0x00100000;
BOOT_STACK_SIZE  = 65536;

PHDRS
{
    abanto_boot   PT_LOAD FLAGS(5); /* PF_R | PF_X (32-bit PVH physical entry -> 64-bit trampoline) */
    abanto_text   PT_LOAD FLAGS(5); /* PF_R | PF_X (strict W^X higher-half code) */
    abanto_rodata PT_LOAD FLAGS(4); /* PF_R */
    abanto_data   PT_LOAD FLAGS(6); /* PF_R | PF_W */
    abanto_note   PT_NOTE FLAGS(4); /* Xen PVH ELF note for QEMU -machine pc -kernel */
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

    .note.Xen ALIGN(4) : AT(ADDR(.note.Xen))
    {
        KEEP(*(.note.Xen))
    } :abanto_boot :abanto_note

    . = KERNEL_VIRT_BASE + KERNEL_PHYS_BASE + 0x10000;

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

    __abanto_kernel_end = ALIGN(4K);

    /DISCARD/ :
    {
        *(.eh_frame)
        *(.note.gnu.*)
        *(.comment)
    }
}
