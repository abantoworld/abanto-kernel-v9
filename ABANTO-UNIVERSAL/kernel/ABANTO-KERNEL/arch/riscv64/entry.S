/* SPDX-License-Identifier: Apache-2.0 OR MIT
 * Project: ABANTO-KERNEL (AK) V9.0
 * Target:  RISC-V 64 Early Entry Stub (OpenSBI S-mode -> Core 01)
 * ABI:     a0 = hart ID, a1 = pointer to 64-byte AbantoBootDescriptor (or FDT handoff)
 */

.section .text.boot, "ax"
.global abanto_kernel_entry
.extern abanto_kernel_rust_entry
.extern __abanto_bss_start
.extern __abanto_bss_end
.extern __abanto_stack_top

abanto_kernel_entry:
    /* Mask supervisor interrupts during early bring-up. */
    csrci sstatus, 0x2

    /* Preserve boot handoff registers in s0/s1 across BSS zeroing. */
    mv s0, a0
    mv s1, a1

    /* Zero .bss cleanly before entering Rust core. */
    la t0, __abanto_bss_start
    la t1, __abanto_bss_end
.abanto_rv64_bss_loop:
    bgeu t0, t1, .abanto_rv64_bss_done
    sd   zero, 0(t0)
    addi t0, t0, 8
    j    .abanto_rv64_bss_loop
.abanto_rv64_bss_done:

    /* Install 16-byte-aligned supervisor boot stack. */
    la sp, __abanto_stack_top

    /* Forward handoff arguments (hart ID in a0, descriptor/FDT in a1). */
    mv a0, s0
    mv a1, s1
    call abanto_kernel_rust_entry

.abanto_rv64_halt_loop:
    wfi
    j    .abanto_rv64_halt_loop
