// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-boot-manager (Hardware Bootstrap Layer)
// Environment: #![no_std], zero unsafe, zero alloc

//! Original 32-byte `ABBT` (Abanto Boot Table) firmware-to-kernel handoff record.
//!
//! Produced by `boot-manager/` after verifying the 32-byte `AKB8` (and optional
//! `AOS8`/`AUI8`) envelopes from UEFI, Device-Tree, or OpenSBI and selecting
//! Boot Mode 1–4. Coexists cleanly with the 64-byte `AbantoBootDescriptor`.

use core::mem::{align_of, size_of};

use abanto_kernel_abi::{AbantoArchId, AbantoBootMode, AbantoKernelError, ABANTO_KERNEL_ABI_MAJOR};

/// Canonical 4-byte signature for the Abanto Boot Table ("ABBT").
pub const MAGIC_ABBT: [u8; 4] = *b"ABBT";

/// Exact serialized size of [`AbbtHandoff`] in bytes.
pub const ABBT_SIZE_BYTES: usize = 32;

/// `ABBT` schema version aligned with ABANTO v9.0.
pub const ABBT_FORMAT_VERSION: u16 = 9;

/// `ABBT` flag: `abanto-os.aos` (`AOS8`) domain scheduled at launch.
pub const ABBT_FLAG_LOAD_AOS8: u16 = 1 << 0;
/// `ABBT` flag: `asutra-gui.aui` (`AUI8`) domain scheduled at launch.
pub const ABBT_FLAG_LOAD_AUI8: u16 = 1 << 1;
/// `ABBT` flag: linear scanout framebuffer verified.
pub const ABBT_FLAG_HAS_FRAMEBUFFER: u16 = 1 << 2;
/// `ABBT` flag: local interrupts masked cleanly on kernel entry.
pub const ABBT_FLAG_IRQ_MASKED: u16 = 1 << 3;
/// `ABBT` flag: `abanto-kernel.akb` (`AKB8`) 32-byte envelope verified.
pub const ABBT_FLAG_AKB8_VERIFIED: u16 = 1 << 4;

/// Padding-free 32-byte little-endian `ABBT` handoff table.
///
/// Field layout:
/// - `0..4`: `magic` (`*b"ABBT"`)
/// - `4..6`: `format_version` (`9`)
/// - `6..8`: `arch_id` (`AbantoArchId`: 1=x86_64, 2=AArch64, 3=RISC-V 64)
/// - `8..10`: `boot_mode` (`AbantoBootMode`: 0..=5)
/// - `10..12`: `flags` (`ABBT_FLAG_*`)
/// - `12..14`: `abi_major` (`ABANTO_KERNEL_ABI_MAJOR`)
/// - `14..16`: `cpu_hint` (saturated logical CPU count `>= 1`)
/// - `16..24`: `memory_map_phys` (64-bit physical address of `AbantoMemoryRegion` table)
/// - `24..32`: `platform_table_phys` (ACPI RSDP or FDT physical address, `0` if absent)
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AbbtHandoff {
    /// 4-byte ASCII signature (`*b"ABBT"`).
    pub magic: [u8; 4],
    /// Schema format version (`ABBT_FORMAT_VERSION`).
    pub format_version: u16,
    /// Target CPU ISA (`AbantoArchId`).
    pub arch_id: u16,
    /// Selected boot personality (`AbantoBootMode`).
    pub boot_mode: u16,
    /// Verified bootstrap state flags (`ABBT_FLAG_*`).
    pub flags: u16,
    /// Expected `abanto-kernel-abi` major version.
    pub abi_major: u16,
    /// Logical CPU count reported by firmware (`>= 1`).
    pub cpu_hint: u16,
    /// Physical pointer to the normalized memory map table.
    pub memory_map_phys: u64,
    /// Physical pointer to ACPI RSDP or Flattened Device Tree (`0` if absent).
    pub platform_table_phys: u64,
}

impl AbbtHandoff {
    /// Constructs a canonical 32-byte `ABBT` handoff table.
    pub const fn new(
        arch: AbantoArchId,
        boot_mode: AbantoBootMode,
        flags: u16,
        cpu_hint: u16,
        memory_map_phys: u64,
        platform_table_phys: u64,
    ) -> Self {
        Self {
            magic: MAGIC_ABBT,
            format_version: ABBT_FORMAT_VERSION,
            arch_id: arch as u16,
            boot_mode: boot_mode as u16,
            flags,
            abi_major: ABANTO_KERNEL_ABI_MAJOR,
            cpu_hint,
            memory_map_phys,
            platform_table_phys,
        }
    }

    /// Validates magic, version, ISA, boot mode, ABI major, interrupt-mask flag, and pointers.
    pub const fn validate(&self) -> Result<(), AbantoKernelError> {
        if self.magic[0] != MAGIC_ABBT[0]
            || self.magic[1] != MAGIC_ABBT[1]
            || self.magic[2] != MAGIC_ABBT[2]
            || self.magic[3] != MAGIC_ABBT[3]
        {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.format_version != ABBT_FORMAT_VERSION || self.abi_major != ABANTO_KERNEL_ABI_MAJOR {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.arch_id < 1 || self.arch_id > 3 {
            return Err(AbantoKernelError::UnsupportedArch);
        }
        if self.boot_mode > (AbantoBootMode::DirectGuiMode as u16) {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.cpu_hint == 0 || self.memory_map_phys == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if (self.flags & ABBT_FLAG_IRQ_MASKED) == 0 || (self.flags & ABBT_FLAG_AKB8_VERIFIED) == 0 {
            return Err(AbantoKernelError::InvalidState);
        }
        // Mode 4 (DirectGuiMode) strictly forbids loading abanto-os.aos (AOS8).
        if self.boot_mode == (AbantoBootMode::DirectGuiMode as u16)
            && (self.flags & ABBT_FLAG_LOAD_AOS8) != 0
        {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        Ok(())
    }

    /// Encodes the 32-byte `ABBT` table into canonical little-endian bytes (zero `unsafe`).
    pub const fn to_le_bytes(&self) -> [u8; ABBT_SIZE_BYTES] {
        let fv = self.format_version.to_le_bytes();
        let ar = self.arch_id.to_le_bytes();
        let bm = self.boot_mode.to_le_bytes();
        let fl = self.flags.to_le_bytes();
        let ab = self.abi_major.to_le_bytes();
        let ch = self.cpu_hint.to_le_bytes();
        let mm = self.memory_map_phys.to_le_bytes();
        let pt = self.platform_table_phys.to_le_bytes();
        [
            self.magic[0],
            self.magic[1],
            self.magic[2],
            self.magic[3],
            fv[0],
            fv[1],
            ar[0],
            ar[1],
            bm[0],
            bm[1],
            fl[0],
            fl[1],
            ab[0],
            ab[1],
            ch[0],
            ch[1],
            mm[0],
            mm[1],
            mm[2],
            mm[3],
            mm[4],
            mm[5],
            mm[6],
            mm[7],
            pt[0],
            pt[1],
            pt[2],
            pt[3],
            pt[4],
            pt[5],
            pt[6],
            pt[7],
        ]
    }

    /// Decodes a canonical little-endian 32-byte `ABBT` table (zero `unsafe`).
    pub const fn from_le_bytes(b: [u8; ABBT_SIZE_BYTES]) -> Self {
        Self {
            magic: [b[0], b[1], b[2], b[3]],
            format_version: u16::from_le_bytes([b[4], b[5]]),
            arch_id: u16::from_le_bytes([b[6], b[7]]),
            boot_mode: u16::from_le_bytes([b[8], b[9]]),
            flags: u16::from_le_bytes([b[10], b[11]]),
            abi_major: u16::from_le_bytes([b[12], b[13]]),
            cpu_hint: u16::from_le_bytes([b[14], b[15]]),
            memory_map_phys: u64::from_le_bytes([
                b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23],
            ]),
            platform_table_phys: u64::from_le_bytes([
                b[24], b[25], b[26], b[27], b[28], b[29], b[30], b[31],
            ]),
        }
    }
}

// Compile-time exact 32-byte, 8-byte-aligned wire layout lock.
const _: [(); 32] = [(); size_of::<AbbtHandoff>()];
const _: [(); 8] = [(); align_of::<AbbtHandoff>()];
