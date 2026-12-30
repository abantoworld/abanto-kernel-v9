/* SPDX-License-Identifier: Apache-2.0 OR MIT
 * Project: ABANTO-KERNEL (AK) V9.0
 * Target:  x86_64 Early Entry Stub (Hardware Bootstrap -> Core 01)
 * ABI:     rdi = pointer to 64-byte AbantoBootDescriptor
 */

.section .text.boot, "ax"
.global abanto_kernel_entry
.extern abanto_kernel_rust_entry
.extern __abanto_bss_start
.extern __abanto_bss_end
.extern __abanto_stack_top

abanto_kernel_entry:
    cli
    /* Preserve AbantoBootDescriptor pointer in r12 across BSS zeroing. */
    mov %rdi, %r12

    /* Zero .bss cleanly before entering Rust core. */
    lea __abanto_bss_start(%rip), %rdi
    lea __abanto_bss_end(%rip), %rcx
    sub %rdi, %rcx
    shr $3, %rcx
    xor %rax, %rax
    rep stosq

    /* Install 16-byte-aligned higher-half boot stack. */
    lea __abanto_stack_top(%rip), %rsp
    and $-16, %rsp

    /* Forward AbantoBootDescriptor pointer (rdi) and secondary arg (rsi = 0). */
    mov %r12, %rdi
    xor %rsi, %rsi
    call abanto_kernel_rust_entry

.abanto_x86_halt_loop:
    cli
    hlt
    jmp .abanto_x86_halt_loop
