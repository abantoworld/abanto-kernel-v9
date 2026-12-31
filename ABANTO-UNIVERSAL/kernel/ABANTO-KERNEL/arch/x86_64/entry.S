/* SPDX-License-Identifier: Apache-2.0 OR MIT
 * Project: ABANTO-KERNEL (AK) V9.0
 * Target:  x86_64 Early Entry Stub (QEMU PVH 32-bit -> Long Mode -> Core 01)
 * ABI:     rdi = pointer to 64-byte AbantoBootDescriptor / PVH hvm_start_info
 */

.section .note.Xen, "a", @note
.align 4
    .long 4                     /* n_namesz: "Xen\0" */
    .long 4                     /* n_descsz: 32-bit physical entry */
    .long 18                    /* n_type: XEN_ELFNOTE_PHYS32_ENTRY */
    .asciz "Xen"
.align 4
    .long abanto_pvh_entry32
.align 4

.section .text.boot, "ax"
.code32
.global abanto_pvh_entry32
.extern __abanto_boot_pt_phys
.extern abanto_kernel_rust_entry
.extern __abanto_bss_start
.extern __abanto_bss_end
.extern __abanto_stack_top

abanto_pvh_entry32:
    cli
    cld
    /* Preserve 32-bit PVH hvm_start_info physical pointer in ebp. */
    movl %ebx, %ebp

    /* Zero 4 x 4 KiB early boot page tables (PML4, PDPT_LOW, PDPT_HIGH, PD_0_1G). */
    movl $__abanto_boot_pt_phys, %edi
    movl $4096, %ecx
    xorl %eax, %eax
    rep stosl

    /* PML4[0] -> PDPT_LOW (+0x1000), PML4[511] -> PDPT_HIGH (+0x2000). */
    movl $__abanto_boot_pt_phys, %esi
    leal 0x1003(%esi), %eax
    movl %eax, (%esi)
    leal 0x2003(%esi), %eax
    movl %eax, 0x0FF8(%esi)

    /* PDPT_LOW[0] -> PD (+0x3000), PDPT_HIGH[510] -> PD (+0x3000). */
    leal 0x3003(%esi), %eax
    movl %eax, 0x1000(%esi)
    movl %eax, 0x2FF0(%esi)

    /* Map 512 x 2 MiB pages (0..1 GiB) both identically and at 0xFFFFFFFF80000000.. (no pdpe1gb required). */
    leal 0x3000(%esi), %edi
    movl $512, %ecx
    movl $0x00000083, %eax
1:
    movl %eax, (%edi)
    movl $0, 4(%edi)
    addl $0x00200000, %eax
    addl $8, %edi
    decl %ecx
    jnz 1b

    /* Enable PAE (CR4.PAE), load CR3, enable IA-32e Long Mode (EFER.LME), enable PG+PE. */
    movl %cr4, %eax
    orl $0x20, %eax
    movl %eax, %cr4

    movl %esi, %cr3

    movl $0xC0000080, %ecx
    rdmsr
    orl $0x100, %eax
    wrmsr

    movl %cr0, %eax
    orl $0x80000001, %eax
    movl %eax, %cr0

    lgdt abanto_boot_gdt_desc
    ljmp $0x08, $abanto_pvh_trampoline64

.code64
abanto_pvh_trampoline64:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movw %ax, %fs
    movw %ax, %gs
    movl %ebp, %edi
    xorl %esi, %esi

.global abanto_kernel_entry
abanto_kernel_entry:
    cli
    /* Preserve primary (AbantoBootDescriptor/PVH) and secondary (ABBT) pointers across BSS zeroing. */
    mov %rdi, %r12
    mov %rsi, %r13

    /* Zero .bss cleanly before entering Rust core. */
    movabs $__abanto_bss_start, %rdi
    movabs $__abanto_bss_end, %rcx
    sub %rdi, %rcx
    shr $3, %rcx
    xor %rax, %rax
    rep stosq

    /* Install 16-byte-aligned higher-half boot stack. */
    movabs $__abanto_stack_top, %rsp
    and $-16, %rsp

    /* Forward primary arg (rdi) and secondary arg (rsi = ABBT or 0) into higher-half Rust core. */
    mov %r12, %rdi
    mov %r13, %rsi
    movabs $abanto_kernel_rust_entry, %rax
    call *%rax

.abanto_x86_halt_loop:
    cli
    hlt
    jmp .abanto_x86_halt_loop

.align 16
abanto_boot_gdt:
    .quad 0x0000000000000000
    .quad 0x00AF9A000000FFFF    /* 0x08: 64-bit Ring-0 Code */
    .quad 0x00CF92000000FFFF    /* 0x10: 64-bit Ring-0 Data */
abanto_boot_gdt_desc:
    .word (3 * 8 - 1)
    .long abanto_boot_gdt
