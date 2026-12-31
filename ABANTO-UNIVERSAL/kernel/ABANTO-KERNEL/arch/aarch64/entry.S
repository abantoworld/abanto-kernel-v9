/* SPDX-License-Identifier: Apache-2.0 OR MIT
 * Project: ABANTO-KERNEL (AK) V9.0
 * Target:  AArch64 (ARM64) Early Entry Stub (Hardware Bootstrap -> MMU -> Core 01)
 * ABI:     x0 = pointer to 64-byte AbantoBootDescriptor / DTB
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
    /* Mask DAIF interrupts during early bring-up. */
    msr daifset, #0xF

    /* Preserve primary (AbantoBootDescriptor/DTB) and secondary (ABBT) pointers in callee-saved regs. */
    mov x19, x0
    mov x20, x1

    /* Drop cleanly from EL2 to EL1 if firmware handed off in EL2. */
    mrs x9, CurrentEL
    lsr x9, x9, #2
    cmp x9, #2
    b.ne .abanto_arm64_el1
    mov x10, #(1 << 31)
    msr hcr_el2, x10
    mov x10, #0x3
    msr cnthctl_el2, x10
    msr cntvoff_el2, xzr
    mov x10, #0x3C5
    msr spsr_el2, x10
    adr x10, .abanto_arm64_el1
    msr elr_el2, x10
    eret

.abanto_arm64_el1:
    /* Enable EL1 FP/SIMD access (required by +neon,+fp-armv8 target spec). */
    mov x9, #(3 << 20)
    msr cpacr_el1, x9
    isb

    /* Zero .bss at physical addresses before enabling MMU. */
    ldr x1, =__abanto_bss_phys_start
    ldr x2, =__abanto_bss_phys_end
.abanto_arm64_bss_loop:
    cmp  x1, x2
    b.hs .abanto_arm64_bss_done
    str  xzr, [x1], #8
    b    .abanto_arm64_bss_loop
.abanto_arm64_bss_done:

    /* Zero 4 x 4 KiB pages (16 KiB) for TTBR0_L0, TTBR0_L1, TTBR1_L0, TTBR1_L1. */
    ldr x4, =__abanto_boot_pt_phys
    mov x5, x4
    add x6, x4, #16384
.abanto_arm64_pt_zero:
    cmp  x5, x6
    b.hs .abanto_arm64_pt_ready
    str  xzr, [x5], #8
    b    .abanto_arm64_pt_zero
.abanto_arm64_pt_ready:

    /* TTBR0_L0[0] -> TTBR0_L1 (+0x1000) */
    add x7, x4, #0x1000
    orr x8, x7, #0x3
    str x8, [x4]

    /* TTBR0_L1[0] = 0x0000_0000..0x4000_0000 Device-nGnRE (PL011 UART @ 0x09000000) */
    movz x8, #0x0405
    str x8, [x7]

    /* TTBR0_L1[1] = 0x4000_0000..0x8000_0000 Normal cacheable RAM */
    ldr x8, =0x0000000040000701
    str x8, [x7, #8]

    /* TTBR1_L0[0] -> TTBR1_L1 (+0x3000) */
    add x9, x4, #0x3000
    orr x8, x9, #0x3
    add x10, x4, #0x2000
    str x8, [x10]

    /* TTBR1_L1[1] = 0xFFFF_0000_4000_0000.. -> 0x4000_0000 Normal cacheable RAM */
    ldr x8, =0x0000000040000701
    str x8, [x9, #8]

    /* Configure MAIR_EL1 (Attr0=0xFF Normal, Attr1=0x04 Device) & TCR_EL1 (48-bit VA). */
    movz x8, #0x04FF
    msr mair_el1, x8
    ldr x8, =0x00000002B5103510
    msr tcr_el1, x8
    msr ttbr0_el1, x4
    msr ttbr1_el1, x10
    dsb sy
    isb
    tlbi vmalle1
    dsb sy
    isb

    /* Enable MMU + D-cache + I-cache in SCTLR_EL1. */
    mrs x8, sctlr_el1
    movz x9, #0x1005
    orr x8, x8, x9
    msr sctlr_el1, x8
    dsb sy
    isb

    /* Install 16-byte-aligned higher-half boot stack and jump to Rust core. */
    ldr  x3, =__abanto_stack_top
    mov  sp, x3
    mov  x0, x19
    mov  x1, x20
    ldr  x8, =abanto_kernel_rust_entry
    br   x8

.abanto_arm64_halt_loop:
    wfe
    b    .abanto_arm64_halt_loop
