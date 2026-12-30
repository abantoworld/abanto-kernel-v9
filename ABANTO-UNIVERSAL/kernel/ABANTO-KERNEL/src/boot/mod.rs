// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — Milestone 1)
// Environment: #![no_std], zero unsafe, zero alloc

//! Strict architecture-neutral boot handoff validation.
//!
//! Validates firmware-provided [`AukBootDescriptor`] values prior to entering
//! architecture-specific bring-up. Preserves the exact 64-byte v1.0 wire layout.

use auk_kernel_abi::{
    AukArchId, AukBootDescriptor, AukBootMode, AUK_BOOT_MAGIC, AUK_KERNEL_ABI_MAJOR,
};

use crate::arch::descriptor_for;
use crate::hal::ArchDescriptor;

/// Errors emitted during strict boot handoff validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootHandoffError {
    /// `magic` did not match `AUK_BOOT_MAGIC`.
    InvalidMagic,
    /// `abi_major` did not match `AUK_KERNEL_ABI_MAJOR`.
    IncompatibleAbiMajor,
    /// `arch_id` was not a recognized [`AukArchId`].
    UnsupportedArch,
    /// `boot_mode` was not a recognized [`AukBootMode`].
    InvalidBootMode,
    /// `reserved` was non-zero (violates v1.0 handoff contract).
    NonZeroReserved,
    /// `memory_map_len > 0` with null `memory_map_ptr`.
    NullMemoryMapPointer,
    /// `framebuffer_dims != 0` with zero `framebuffer_phys` (or zero width/height).
    InconsistentFramebuffer,
}

/// Validated, architecture-neutral boot metadata produced from [`AukBootDescriptor`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValidatedBootInfo {
    /// Validated architecture identifier.
    pub arch_id: AukArchId,
    /// Static descriptor for the boot architecture.
    pub arch: ArchDescriptor,
    /// Validated requested boot personality.
    pub boot_mode: AukBootMode,
    /// Optional logical CPU count hint reported by firmware.
    pub logical_cpu_hint: u32,
    /// True when the firmware supplied a linear framebuffer base + non-zero dims.
    pub has_framebuffer: bool,
    /// True when the firmware supplied an ACPI RSDP or Flattened Device Tree pointer.
    pub has_platform_table: bool,
}

/// Parses raw `AukBootDescriptor::arch_id` without unsafe transmutes.
#[inline]
pub const fn parse_arch_id(raw: u16) -> Result<AukArchId, BootHandoffError> {
    match raw {
        1 => Ok(AukArchId::X86_64),
        2 => Ok(AukArchId::AArch64),
        3 => Ok(AukArchId::RiscV64),
        _ => Err(BootHandoffError::UnsupportedArch),
    }
}

/// Parses raw `AukBootDescriptor::boot_mode` without unsafe transmutes.
#[inline]
pub const fn parse_boot_mode(raw: u16) -> Result<AukBootMode, BootHandoffError> {
    match raw {
        0 => Ok(AukBootMode::MinimalKernel),
        1 => Ok(AukBootMode::CliMode),
        2 => Ok(AukBootMode::HeadlessMode),
        3 => Ok(AukBootMode::RecoveryMode),
        4 => Ok(AukBootMode::GuiMode),
        5 => Ok(AukBootMode::DirectGuiMode),
        _ => Err(BootHandoffError::InvalidBootMode),
    }
}

/// Strictly validates a firmware-supplied [`AukBootDescriptor`] against v1.x invariants.
pub const fn validate_boot_descriptor_strict(
    desc: &AukBootDescriptor,
) -> Result<ValidatedBootInfo, BootHandoffError> {
    if desc.magic != AUK_BOOT_MAGIC {
        return Err(BootHandoffError::InvalidMagic);
    }
    if desc.abi_major != AUK_KERNEL_ABI_MAJOR {
        return Err(BootHandoffError::IncompatibleAbiMajor);
    }
    let arch_id = match parse_arch_id(desc.arch_id) {
        Ok(id) => id,
        Err(e) => return Err(e),
    };
    let boot_mode = match parse_boot_mode(desc.boot_mode) {
        Ok(mode) => mode,
        Err(e) => return Err(e),
    };
    if desc.reserved != 0 {
        return Err(BootHandoffError::NonZeroReserved);
    }
    if desc.memory_map_len > 0 && desc.memory_map_ptr == 0 {
        return Err(BootHandoffError::NullMemoryMapPointer);
    }
    let fb_width = (desc.framebuffer_dims >> 32) as u32;
    let fb_height = desc.framebuffer_dims as u32;
    let has_framebuffer = if desc.framebuffer_phys == 0 {
        if desc.framebuffer_dims != 0 {
            return Err(BootHandoffError::InconsistentFramebuffer);
        }
        false
    } else {
        if fb_width == 0 || fb_height == 0 {
            return Err(BootHandoffError::InconsistentFramebuffer);
        }
        true
    };

    Ok(ValidatedBootInfo {
        arch_id,
        arch: descriptor_for(arch_id),
        boot_mode,
        logical_cpu_hint: desc.logical_cpu_hint,
        has_framebuffer,
        has_platform_table: desc.platform_table_phys != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use auk_kernel_abi::AUK_KERNEL_ABI_MINOR;

    fn sample_desc(arch_id: AukArchId, boot_mode: AukBootMode) -> AukBootDescriptor {
        AukBootDescriptor {
            magic: AUK_BOOT_MAGIC,
            abi_major: AUK_KERNEL_ABI_MAJOR,
            abi_minor: AUK_KERNEL_ABI_MINOR,
            arch_id: arch_id as u16,
            boot_mode: boot_mode as u16,
            memory_map_ptr: 0x20_0000,
            memory_map_len: 4,
            logical_cpu_hint: 4,
            platform_table_phys: 0x10_0000,
            framebuffer_phys: 0,
            framebuffer_dims: 0,
            reserved: 0,
        }
    }

    #[test]
    fn validates_all_three_arches_headless_and_gui() {
        for arch in [AukArchId::X86_64, AukArchId::AArch64, AukArchId::RiscV64] {
            let info = validate_boot_descriptor_strict(&sample_desc(arch, AukBootMode::MinimalKernel))
                .expect("valid minimal boot");
            assert_eq!(info.arch_id, arch);
            assert_eq!(info.boot_mode, AukBootMode::MinimalKernel);
            assert!(!info.has_framebuffer);
            assert!(info.has_platform_table);

            let direct_gui =
                validate_boot_descriptor_strict(&sample_desc(arch, AukBootMode::DirectGuiMode))
                    .expect("valid direct gui boot");
            assert_eq!(direct_gui.boot_mode, AukBootMode::DirectGuiMode);
        }
        let mut with_fb = sample_desc(AukArchId::AArch64, AukBootMode::GuiMode);
        with_fb.framebuffer_phys = 0x5000_0000;
        with_fb.framebuffer_dims = (1920u64 << 32) | 1080u64;
        assert!(validate_boot_descriptor_strict(&with_fb).expect("fb ok").has_framebuffer);
    }

    #[test]
    fn rejects_invalid_boot_handoffs() {
        let mut d = sample_desc(AukArchId::X86_64, AukBootMode::HeadlessMode);
        d.magic = 0;
        assert_eq!(validate_boot_descriptor_strict(&d), Err(BootHandoffError::InvalidMagic));

        let mut d = sample_desc(AukArchId::X86_64, AukBootMode::HeadlessMode);
        d.reserved = 1;
        assert_eq!(validate_boot_descriptor_strict(&d), Err(BootHandoffError::NonZeroReserved));

        let mut d = sample_desc(AukArchId::X86_64, AukBootMode::HeadlessMode);
        d.memory_map_ptr = 0;
        assert_eq!(
            validate_boot_descriptor_strict(&d),
            Err(BootHandoffError::NullMemoryMapPointer)
        );

        let mut d = sample_desc(AukArchId::X86_64, AukBootMode::GuiMode);
        d.framebuffer_dims = 1920u64 << 32; // phys is 0 while dims != 0
        assert_eq!(
            validate_boot_descriptor_strict(&d),
            Err(BootHandoffError::InconsistentFramebuffer)
        );

        let mut d = sample_desc(AukArchId::RiscV64, AukBootMode::CliMode);
        d.boot_mode = 99;
        assert_eq!(validate_boot_descriptor_strict(&d), Err(BootHandoffError::InvalidBootMode));
    }
}
