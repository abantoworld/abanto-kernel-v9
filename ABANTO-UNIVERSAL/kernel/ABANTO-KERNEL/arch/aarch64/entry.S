/* SPDX-License-Identifier: Apache-2.0 OR MIT
 * Project: ABANTO-KERNEL (AK) V9.0
 * Target:  AArch64 (ARM64) Early Entry Stub (Hardware Bootstrap -> Core 01)
 * ABI:     x0 = pointer to 64-byte AbantoBootDescriptor
 */

.section .text.boot, "ax"
.global abanto_kernel_entry
.extern abanto_kernel_rust_entry
.extern __abanto_bss_start
.extern __abanto_bss_end
.extern __abanto_stack_top

abanto_kernel_entry:
    /* Mask DAIF interrupts during early bring-up. */
    msr daifset, #0xF

    /* Preserve AbantoBootDescriptor pointer in callee-saved x19. */
    mov x19, x0

    /* Zero .bss cleanly before entering Rust core. */
    adrp x1, __abanto_bss_start
    add  x1, x1, :lo12:__abanto_bss_start
    adrp x2, __abanto_bss_end
    add  x2, x2, :lo12:__abanto_bss_end
.abanto_arm64_bss_loop:
    cmp  x1, x2
    b.hs .abanto_arm64_bss_done
    str  xzr, [x1], #8
    b    .abanto_arm64_bss_loop
.abanto_arm64_bss_done:

    /* Install 16-byte-aligned higher-half boot stack. */
    adrp x3, __abanto_stack_top
    add  x3, x3, :lo12:__abanto_stack_top
    mov  sp, x3

    /* Forward AbantoBootDescriptor pointer (x0) and secondary arg (x1 = 0). */
    mov  x0, x19
    mov  x1, xzr
    bl   abanto_kernel_rust_entry

.abanto_arm64_halt_loop:
    wfe
    b    .abanto_arm64_halt_loop
