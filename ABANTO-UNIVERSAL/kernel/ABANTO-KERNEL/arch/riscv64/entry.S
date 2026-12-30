/* SPDX-License-Identifier: Apache-2.0 OR MIT
 * Project: ABANTO-KERNEL (AK) V9.0
 * Target:  RISC-V 64 Early Entry Stub (OpenSBI S-mode -> Sv39 MMU -> Core 01)
 * ABI:     a0 = hart ID, a1 = pointer to 64-byte AbantoBootDescriptor (or FDT handoff)
 */

.section .text.boot, "ax"
.global abanto_kernel_entry
.extern abanto_kernel_rust_entry
.extern __abanto_bss_start
.extern __abanto_bss_phys_start
.extern __abanto_bss_phys_end
.extern __abanto_boot_pt_phys
.extern __abanto_stack_top

abanto_kernel_entry:
    /* Mask supervisor interrupts during early bring-up. */
    csrci sstatus, 0x2

    /* Preserve boot handoff registers in s0/s1 across BSS zeroing & MMU setup. */
    mv s0, a0
    mv s1, a1

    /* Zero .bss cleanly at physical addresses before enabling Sv39 MMU. */
    ld t0, .L_bss_phys_start
    ld t1, .L_bss_phys_end
.abanto_rv64_bss_loop:
    bgeu t0, t1, .abanto_rv64_bss_done
    sd   zero, 0(t0)
    addi t0, t0, 8
    j    .abanto_rv64_bss_loop
.abanto_rv64_bss_done:

    /* Zero 4 KiB Sv39 root page table. */
    ld t0, .L_boot_pt_phys
    mv t1, t0
    li t2, 4096
    add t2, t0, t2
.abanto_rv64_pt_zero:
    bgeu t1, t2, .abanto_rv64_pt_ready
    sd   zero, 0(t1)
    addi t1, t1, 8
    j    .abanto_rv64_pt_zero
.abanto_rv64_pt_ready:

    /* Entry 0 (0x0000_0000..0x4000_0000): 1 GiB leaf R|W|X|A|D|V -> 0x0000_0000 (UART) */
    li t3, 0xCF
    sd t3, 0(t0)

    /* Entry 2 (0x8000_0000..0xC000_0000): 1 GiB leaf -> 0x8000_0000 (RAM & slots) */
    li t3, 0x200000CF
    sd t3, 16(t0)

    /* Entry 258 (0xFFFF_FFC0_8000_0000..): 1 GiB leaf -> 0x8000_0000 (Higher-half kernel) */
    li t4, 2064
    add t4, t0, t4
    sd t3, 0(t4)

    /* Enable Sv39 paging (satp.MODE = 8) and flush TLB. */
    srli t0, t0, 12
    li   t1, 8
    slli t1, t1, 60
    or   t0, t0, t1
    csrw satp, t0
    sfence.vma zero, zero

    /* Install 16-byte-aligned higher-half supervisor boot stack and jump to Rust core. */
    ld sp, .L_stack_top
    mv a0, s0
    mv a1, s1
    ld t0, .L_rust_entry
    jr t0

.abanto_rv64_halt_loop:
    wfi
    j    .abanto_rv64_halt_loop

.align 3
.L_bss_phys_start:
    .dword __abanto_bss_phys_start
.L_bss_phys_end:
    .dword __abanto_bss_phys_end
.L_boot_pt_phys:
    .dword __abanto_boot_pt_phys
.L_stack_top:
    .dword __abanto_stack_top
.L_rust_entry:
    .dword abanto_kernel_rust_entry
