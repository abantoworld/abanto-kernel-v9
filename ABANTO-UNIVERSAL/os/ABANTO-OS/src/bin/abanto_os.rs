// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Binary: abanto-os.aos (Ring-3 Independent Operating System Image)

//! Standalone `#![no_std]` Ring-3 `abanto-os.aos` ELF artifact embedding its
//! canonical 32-byte `AOS8` envelope (`ENV8_FLAG_HEADLESS_OK | ENV8_FLAG_ISOLATED_PIE`).

#![no_std]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(target_os = "none")]
use abanto_os::ServiceRegistry;

const AOS8_ENV_BYTES: [u8; 32] = {
    let fv = 8u16.to_le_bytes();
    let arch = (1u16 | 2u16 | 4u16).to_le_bytes();
    let kind = 2u16.to_le_bytes();
    let flags = ((1u16 << 0) | (1u16 << 3)).to_le_bytes();
    let abi = ((1u32 << 16) | 1u32).to_le_bytes();
    let payload = 64u64.to_le_bytes();
    let seal_off = 96u32.to_le_bytes();
    let seal_len = 32u32.to_le_bytes();
    [
        b'A', b'O', b'S', b'8', fv[0], fv[1], arch[0], arch[1], kind[0], kind[1], flags[0],
        flags[1], abi[0], abi[1], abi[2], abi[3], payload[0], payload[1], payload[2], payload[3],
        payload[4], payload[5], payload[6], payload[7], seal_off[0], seal_off[1], seal_off[2],
        seal_off[3], seal_len[0], seal_len[1], seal_len[2], seal_len[3],
    ]
};

#[repr(C, align(8))]
struct Aos8Aligned([u8; 32]);

#[no_mangle]
#[link_section = ".abanto.env8"]
static ABANTO_OS_ENV8: Aos8Aligned = Aos8Aligned(AOS8_ENV_BYTES);

#[cfg(target_os = "none")]
#[no_mangle]
extern "C" fn _start() -> ! {
    // SAFETY: Static immutable byte array resides in `.abanto.env8` for image lifetime.
    let marker = unsafe { core::ptr::read_volatile(&ABANTO_OS_ENV8.0[0]) };
    let reg = ServiceRegistry::new();
    let _ = (marker, reg.serving_count());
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
