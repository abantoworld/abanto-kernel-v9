/* ABANTO-KERNEL (AK) V9.0 — AArch64 Ring-3 abanto-os.aos Flat Runtime Linker Script
 * Loaded into the identity-mapped [0x4220_0000, 0x4240_0000) window (strict W^X PHDRS).
 */
OUTPUT_FORMAT(elf64-littleaarch64)
OUTPUT_ARCH(aarch64)
ENTRY(_start)

AOS_BASE = 0x42200000;

PHDRS
{
    abanto_text   PT_LOAD FLAGS(5); /* PF_R | PF_X */
    abanto_rodata PT_LOAD FLAGS(4); /* PF_R */
    abanto_data   PT_LOAD FLAGS(6); /* PF_R | PF_W */
}

SECTIONS
{
    . = AOS_BASE;

    .text ALIGN(4K) : AT(ADDR(.text))
    {
        *(.text .text.*)
    } :abanto_text

    .abanto.env8 ALIGN(8) : AT(ADDR(.abanto.env8))
    {
        KEEP(*(.abanto.env8))
    } :abanto_rodata

    .abanto.os_entry ALIGN(8) : AT(ADDR(.abanto.os_entry))
    {
        KEEP(*(.abanto.os_entry))
    } :abanto_rodata

    .rodata ALIGN(4K) : AT(ADDR(.rodata))
    {
        *(.rodata .rodata.*)
    } :abanto_rodata

    .data ALIGN(4K) : AT(ADDR(.data))
    {
        *(.data .data.*)
    } :abanto_data

    .bss ALIGN(4K) (NOLOAD) : AT(ADDR(.bss))
    {
        *(.bss .bss.*)
        *(COMMON)
    } :abanto_data

    /DISCARD/ :
    {
        *(.eh_frame)
        *(.note.gnu.*)
        *(.comment)
    }
}
