// SPDX-License-Identifier: Apache-2.0 OR MIT
// Repository: ABANTO-DEV-SDK v1.0.0
// Binary: hello-world.aep (Sandboxed Ring-3 AEP8 Application Package)

//! Standalone `#![no_std]` `.aep` ELF artifact consuming ONLY `abanto-core-sdk`
//! and `abanto-app-sdk`. Embeds back-to-back canonical 32-byte `AEP8`
//! [`AbantoEnvelope8`] and 32-byte [`Aep8SandboxManifest`] records.

#![no_std]
#![cfg_attr(target_os = "none", no_main)]

use abanto_core_sdk::AbantoCapRights;
#[cfg(target_os = "none")]
use example_hello_world::HelloWorldApp;

#[repr(C, align(8))]
struct Aep8Bundle {
    env8: [u8; 32],
    sandbox: [u8; 32],
}

const fn build_aep8_bundle() -> Aep8Bundle {
    let fv = 8u16.to_le_bytes();
    let arch = (1u16 | 2u16 | 4u16).to_le_bytes();
    let kind = 5u16.to_le_bytes();
    let env_flags = ((1u16 << 0) | (1u16 << 3)).to_le_bytes();
    let abi = ((1u32 << 16) | 1u32).to_le_bytes();
    let payload = 64u64.to_le_bytes();
    let seal_off = 96u32.to_le_bytes();
    let seal_len = 32u32.to_le_bytes();

    let sbox_ver = 8u16.to_le_bytes();
    let sbox_flags = ((1u16 << 1) | (1u16 << 3)).to_le_bytes();
    let app_id = 7u32.to_le_bytes();
    let entry_off = 0u32.to_le_bytes();
    let caps = (AbantoCapRights::READ.0
        | AbantoCapRights::WRITE.0
        | AbantoCapRights::EXECUTE.0
        | AbantoCapRights::IPC_SEND.0
        | AbantoCapRights::IPC_RECV.0)
        .to_le_bytes();
    let max_pages = 32u32.to_le_bytes();
    let max_eps = 1u32.to_le_bytes();

    Aep8Bundle {
        env8: [
            b'A', b'E', b'P', b'8', fv[0], fv[1], arch[0], arch[1], kind[0], kind[1], env_flags[0],
            env_flags[1], abi[0], abi[1], abi[2], abi[3], payload[0], payload[1], payload[2],
            payload[3], payload[4], payload[5], payload[6], payload[7], seal_off[0], seal_off[1],
            seal_off[2], seal_off[3], seal_len[0], seal_len[1], seal_len[2], seal_len[3],
        ],
        sandbox: [
            b'A', b'E', b'P', b'8', sbox_ver[0], sbox_ver[1], sbox_flags[0], sbox_flags[1],
            app_id[0], app_id[1], app_id[2], app_id[3], entry_off[0], entry_off[1], entry_off[2],
            entry_off[3], caps[0], caps[1], caps[2], caps[3], caps[4], caps[5], caps[6], caps[7],
            max_pages[0], max_pages[1], max_pages[2], max_pages[3], max_eps[0], max_eps[1],
            max_eps[2], max_eps[3],
        ],
    }
}

#[no_mangle]
#[link_section = ".abanto.env8"]
static HELLO_WORLD_AEP8: Aep8Bundle = build_aep8_bundle();

#[cfg(target_os = "none")]
#[no_mangle]
extern "C" fn _start() -> ! {
    // SAFETY: Static immutable bundle resides in `.abanto.env8` for image lifetime.
    let marker = unsafe { core::ptr::read_volatile(&HELLO_WORLD_AEP8.env8[0]) };
    let hdr = HelloWorldApp::package_header();
    let _ = (marker, hdr.flags);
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
