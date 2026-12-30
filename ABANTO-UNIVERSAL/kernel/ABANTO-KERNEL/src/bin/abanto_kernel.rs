// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Binary: abanto-kernel.akb (Ring-0 Universal Bootable Kernel Image)

//! Bootable Ring-0 ELF binary entry for `abanto-kernel.akb` across
//! `x86_64`, `AArch64`, and `RISC-V 64`.

#![no_std]
#![cfg_attr(target_os = "none", no_main)]

use abanto_kernel::{
    AbantoArtifact8Kind, AbantoEnvelope8, ABANTO_KERNEL_ABI_MINOR, ENV8_ARCH_ALL,
    ENV8_FLAG_HEADLESS_OK,
};

/// Canonical 32-byte `AKB8` artifact envelope placed in `.abanto.env8`.
#[no_mangle]
#[link_section = ".abanto.env8"]
static ABANTO_KERNEL_ENV8: [u8; 32] = AbantoEnvelope8::new(
    AbantoArtifact8Kind::KernelAkb8,
    ENV8_ARCH_ALL,
    ENV8_FLAG_HEADLESS_OK,
    ABANTO_KERNEL_ABI_MINOR,
    64,
    96,
    32,
)
.to_le_bytes();

#[cfg(target_os = "none")]
#[used]
static ABANTO_RUST_ENTRY_REF: extern "C" fn(u64, u64) -> ! =
    abanto_kernel::boot::entry::abanto_kernel_rust_entry;

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
core::arch::global_asm!(include_str!("../../arch/x86_64/entry.S"), options(att_syntax));

#[cfg(all(target_os = "none", target_arch = "aarch64"))]
core::arch::global_asm!(include_str!("../../arch/aarch64/entry.S"));

#[cfg(all(target_os = "none", target_arch = "riscv64"))]
core::arch::global_asm!(include_str!("../../arch/riscv64/entry.S"));

/// Reference keeping the `.abanto.env8` envelope and core library linked.
#[no_mangle]
extern "C" fn abanto_kernel_bin_anchor() -> u8 {
    // SAFETY: Static immutable byte array resides in `.abanto.env8` for image lifetime.
    unsafe { core::ptr::read_volatile(&ABANTO_KERNEL_ENV8[0]) }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(not(target_os = "none"))]
fn main() {}
