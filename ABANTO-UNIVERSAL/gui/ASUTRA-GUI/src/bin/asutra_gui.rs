// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Binary: asutra-gui.aui (Ring-3 Independent GPU-Native GUI Engine Image)

//! Standalone `#![no_std]` Ring-3 `asutra-gui.aui` ELF artifact.
//! When compiled with `--no-default-features --features backend-direct-kernel,bare-metal-bin`,
//! advertises Mode 4 Direct Kernel support (`ENV8_FLAG_DIRECT_KERNEL`) with zero `ABANTO-OS`.

#![no_std]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(target_os = "none")]
use asutra_gui::AsutraBackendMode;

#[cfg(feature = "backend-direct-kernel")]
const AUI8_ENV_BYTES: [u8; 32] = abanto_kernel_abi::AbantoEnvelope8::new(
    abanto_kernel_abi::AbantoArtifact8Kind::GuiAui8,
    abanto_kernel_abi::ENV8_ARCH_ALL,
    abanto_kernel_abi::ENV8_FLAG_DIRECT_KERNEL | abanto_kernel_abi::ENV8_FLAG_ISOLATED_PIE,
    abanto_kernel_abi::ABANTO_KERNEL_ABI_MINOR,
    64,
    96,
    32,
)
.to_le_bytes();

#[cfg(not(feature = "backend-direct-kernel"))]
const AUI8_ENV_BYTES: [u8; 32] = {
    let fv = 8u16.to_le_bytes();
    let arch = (1u16 | 2u16 | 4u16).to_le_bytes();
    let kind = 3u16.to_le_bytes();
    let flags = ((1u16 << 2) | (1u16 << 3)).to_le_bytes();
    let abi = ((1u32 << 16) | 1u32).to_le_bytes();
    let payload = 64u64.to_le_bytes();
    let seal_off = 96u32.to_le_bytes();
    let seal_len = 32u32.to_le_bytes();
    [
        b'A', b'U', b'I', b'8', fv[0], fv[1], arch[0], arch[1], kind[0], kind[1], flags[0],
        flags[1], abi[0], abi[1], abi[2], abi[3], payload[0], payload[1], payload[2], payload[3],
        payload[4], payload[5], payload[6], payload[7], seal_off[0], seal_off[1], seal_off[2],
        seal_off[3], seal_len[0], seal_len[1], seal_len[2], seal_len[3],
    ]
};

#[repr(C, align(8))]
struct Aui8Aligned([u8; 32]);

#[no_mangle]
#[link_section = ".abanto.env8"]
static ASUTRA_GUI_ENV8: Aui8Aligned = Aui8Aligned(AUI8_ENV_BYTES);

#[cfg(target_os = "none")]
#[no_mangle]
extern "C" fn _start() -> ! {
    // SAFETY: Static immutable byte array resides in `.abanto.env8` for image lifetime.
    let marker = unsafe { core::ptr::read_volatile(&ASUTRA_GUI_ENV8.0[0]) };
    let mode = AsutraBackendMode::DirectKernel;
    let _ = (marker, mode);
    loop {
        core::hint::spin_loop();
    }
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
