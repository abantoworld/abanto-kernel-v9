// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-boot-manager (Hardware Bootstrap Layer)
// Environment: #![no_std], zero unsafe, zero alloc

//! Independent Hardware Bootstrap Layer (`boot-manager/`) for ABANTO-KERNEL v9.0.
//!
//! Strictly follows the bottom hardware-bootstrap band of the architecture diagram:
//! - Bootloader firmware protocol selection (`UEFI`, `Multiboot/Limine`, `DeviceTree`, `OpenSBI`)
//! - Early Init validation (`AbantoEnvelope8` check for `AKB8` and selected Ring-3 artifacts)
//! - Early Memory Mapping planning (`CR3`, `TTBR0`, `satp`)
//! - Interrupt Controller handoff preparation (`xAPIC`, `GIC`, `PLIC`)
//! - Produces the exact 64-byte [`AbantoBootDescriptor`] consumed by `abanto_kernel_entry`.
//!
//! Independence guarantee: depends ONLY on `abanto-kernel-abi`; zero dependency on
//! `abanto-kernel`, `abanto-os`, `asutra-gui`, `abanto-cli`, or drivers.

#![no_std]

pub mod abbt;
pub mod interrupts;
pub mod memory_map;
pub mod modes;
pub mod uefi;

use abanto_kernel_abi::{
    AbantoArtifact8Kind, AbantoEnvelope8, AbantoArchId, AbantoBootDescriptor, AbantoBootMode,
    AbantoKernelError, AbantoMemoryRegion, ABANTO_BOOT_MAGIC, ABANTO_KERNEL_ABI_MAJOR, ABANTO_KERNEL_ABI_MINOR,
    ENV8_ARCH_AARCH64, ENV8_ARCH_RISCV64, ENV8_ARCH_X86_64,
};

pub use abbt::{
    AbbtHandoff, ABBT_FLAG_AKB8_VERIFIED, ABBT_FLAG_HAS_FRAMEBUFFER, ABBT_FLAG_IRQ_MASKED,
    ABBT_FLAG_LOAD_AOS8, ABBT_FLAG_LOAD_AUI8, ABBT_FORMAT_VERSION, ABBT_SIZE_BYTES, MAGIC_ABBT,
};
pub use interrupts::{
    interrupt_controller_for, validate_interrupt_plan, InterruptBootstrapPlan,
    InterruptControllerKind,
};
pub use memory_map::{
    arch_memory_layout, build_early_memory_plan, EarlyMemoryPlan, RootTranslationRegister,
    MAX_BOOT_MEMORY_REGIONS,
};
pub use modes::{
    check_profile_prerequisites, profile_for_mode, BootModeProfile, PROFILE_CLI_MODE,
    PROFILE_DIRECT_GUI_MODE, PROFILE_GUI_MODE, PROFILE_HEADLESS_MODE, PROFILE_MINIMAL_KERNEL,
    PROFILE_RECOVERY_MODE,
};

/// Firmware entry protocol detected by the platform bootloader stub.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirmwareProtocol {
    /// UEFI firmware handoff (`x86_64`, `AArch64`, `RISC-V 64`).
    Uefi = 1,
    /// Multiboot2 / Limine bootloader handoff.
    MultibootOrLimine = 2,
    /// Flattened Device Tree (FDT/DTB) handoff (`AArch64` / `RISC-V 64` / embedded).
    DeviceTree = 3,
    /// OpenSBI S-mode handoff (`RISC-V 64`).
    OpenSbi = 4,
}

/// Verified inputs provided by the platform firmware loader to build a [`BootPlan`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EarlyBootRequest {
    /// Active target CPU architecture (`x86_64`, `AArch64`, `RISC-V 64`).
    pub arch: AbantoArchId,
    /// Detected firmware protocol.
    pub firmware: FirmwareProtocol,
    /// Requested boot personality (`MinimalKernel`, `CliMode`, `HeadlessMode`, `RecoveryMode`, `GuiMode`, `DirectGuiMode`).
    pub boot_mode: AbantoBootMode,
    /// Physical pointer to the firmware-supplied [`AbantoMemoryRegion`] table.
    pub memory_map_phys: u64,
    /// Logical CPU count reported by firmware (`>= 1`).
    pub logical_cpu_hint: u32,
    /// Physical address of ACPI RSDP or Flattened Device Tree (`0` if absent).
    pub platform_table_phys: u64,
    /// Physical base address of the linear framebuffer (`0` if headless).
    pub framebuffer_phys: u64,
    /// Packed framebuffer dimensions `(width << 32) | height` (`0` if headless).
    pub framebuffer_dims: u64,
    /// Primary interrupt controller MMIO base (`xAPIC`, `GIC`, or `PLIC`).
    pub irq_controller_phys: u64,
    /// Secondary interrupt controller MMIO base (`0` if unused).
    pub irq_secondary_phys: u64,
    /// Maximum number of hardware IRQ lines discovered.
    pub max_irq_lines: u32,
    /// True once local CPU interrupts are masked for safe handoff.
    pub interrupts_masked_on_entry: bool,
    /// 32-byte canonical envelope of `abanto-kernel.akb` (`AKB8`).
    pub kernel_envelope: AbantoEnvelope8,
    /// Total byte length of the loaded `abanto-kernel.akb` image.
    pub kernel_image_bytes: u64,
}

/// Complete, verified Hardware Bootstrap Layer handoff plan ready for `abanto_kernel_entry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BootPlan {
    /// Original 32-byte `ABBT` handoff table produced from firmware + 32-byte envelopes.
    pub abbt: AbbtHandoff,
    /// Architecture-neutral 64-byte boot descriptor handed to `abanto-kernel.akb`.
    pub descriptor: AbantoBootDescriptor,
    /// Active firmware protocol.
    pub firmware: FirmwareProtocol,
    /// Resolved boot personality profile.
    pub profile: BootModeProfile,
    /// Validated early memory layout & root register (`CR3`/`TTBR0`/`satp`).
    pub memory_plan: EarlyMemoryPlan,
    /// Validated early interrupt controller plan (`xAPIC`/`GIC`/`PLIC`).
    pub interrupt_plan: InterruptBootstrapPlan,
}

/// Returns the `ENV8_ARCH_*` bit corresponding to `arch`.
#[inline]
pub const fn env8_arch_bit(arch: AbantoArchId) -> u16 {
    match arch {
        AbantoArchId::X86_64 => ENV8_ARCH_X86_64,
        AbantoArchId::AArch64 => ENV8_ARCH_AARCH64,
        AbantoArchId::RiscV64 => ENV8_ARCH_RISCV64,
    }
}

/// Validates early init inputs, memory map, interrupt controller, boot mode prerequisites,
/// and the `AKB8` 32-byte kernel envelope before producing the final [`BootPlan`].
pub fn prepare_boot_plan(
    req: &EarlyBootRequest,
    memory_map: &[AbantoMemoryRegion],
) -> Result<BootPlan, AbantoKernelError> {
    if req.memory_map_phys == 0 || req.logical_cpu_hint == 0 {
        return Err(AbantoKernelError::InvalidArgument);
    }

    let profile = profile_for_mode(req.boot_mode);
    check_profile_prerequisites(profile, req.framebuffer_phys, req.framebuffer_dims)?;

    // Verify AKB8 32-byte envelope targets this architecture and passes strict bounds checks.
    let kind = req.kernel_envelope.validate(req.kernel_image_bytes)?;
    if kind != AbantoArtifact8Kind::KernelAkb8 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    if (req.kernel_envelope.arch_mask & env8_arch_bit(req.arch)) == 0 {
        return Err(AbantoKernelError::UnsupportedArch);
    }

    let memory_plan = build_early_memory_plan(req.arch, memory_map)?;
    let interrupt_plan = validate_interrupt_plan(
        req.arch,
        req.irq_controller_phys,
        req.irq_secondary_phys,
        req.max_irq_lines,
        req.interrupts_masked_on_entry,
    )?;

    let descriptor = AbantoBootDescriptor {
        magic: ABANTO_BOOT_MAGIC,
        abi_major: ABANTO_KERNEL_ABI_MAJOR,
        abi_minor: ABANTO_KERNEL_ABI_MINOR,
        arch_id: req.arch as u16,
        boot_mode: req.boot_mode as u16,
        memory_map_ptr: req.memory_map_phys,
        memory_map_len: memory_map.len() as u32,
        logical_cpu_hint: req.logical_cpu_hint,
        platform_table_phys: req.platform_table_phys,
        framebuffer_phys: req.framebuffer_phys,
        framebuffer_dims: req.framebuffer_dims,
        reserved: 0,
    };

    let mut abbt_flags = ABBT_FLAG_IRQ_MASKED | ABBT_FLAG_AKB8_VERIFIED;
    if profile.loads_os_aos8 {
        abbt_flags |= ABBT_FLAG_LOAD_AOS8;
    }
    if profile.loads_gui_aui8 {
        abbt_flags |= ABBT_FLAG_LOAD_AUI8;
    }
    if req.framebuffer_phys != 0 && req.framebuffer_dims != 0 {
        abbt_flags |= ABBT_FLAG_HAS_FRAMEBUFFER;
    }
    let cpu_hint_u16 = if req.logical_cpu_hint > (u16::MAX as u32) {
        u16::MAX
    } else {
        req.logical_cpu_hint as u16
    };
    let abbt = AbbtHandoff::new(
        req.arch,
        req.boot_mode,
        abbt_flags,
        cpu_hint_u16,
        req.memory_map_phys,
        req.platform_table_phys,
    );
    abbt.validate()?;

    Ok(BootPlan {
        abbt,
        descriptor,
        firmware: req.firmware,
        profile,
        memory_plan,
        interrupt_plan,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_kernel_abi::{AbantoMemoryKind, ENV8_ARCH_ALL, ENV8_FLAG_HEADLESS_OK};

    fn sample_kernel_env() -> AbantoEnvelope8 {
        AbantoEnvelope8::new(
            AbantoArtifact8Kind::KernelAkb8,
            ENV8_ARCH_ALL,
            ENV8_FLAG_HEADLESS_OK,
            ABANTO_KERNEL_ABI_MINOR,
            4096,
            32 + 4096,
            64,
        )
    }

    fn sample_regions() -> [AbantoMemoryRegion; 2] {
        [
            AbantoMemoryRegion {
                phys_start: 0x0010_0000,
                byte_len: 0x0020_0000,
                kind: AbantoMemoryKind::KernelImage as u32,
                flags: 0,
            },
            AbantoMemoryRegion {
                phys_start: 0x0030_0000,
                byte_len: 0x0100_0000,
                kind: AbantoMemoryKind::Usable as u32,
                flags: 0,
            },
        ]
    }

    #[test]
    fn builds_boot_plan_for_all_three_architectures() {
        let cases = [
            (
                AbantoArchId::X86_64,
                FirmwareProtocol::Uefi,
                RootTranslationRegister::X86Cr3,
                InterruptControllerKind::XApic,
                0xFEE0_0000u64,
            ),
            (
                AbantoArchId::AArch64,
                FirmwareProtocol::DeviceTree,
                RootTranslationRegister::Arm64Ttbr0,
                InterruptControllerKind::Gic,
                0x0800_0000u64,
            ),
            (
                AbantoArchId::RiscV64,
                FirmwareProtocol::OpenSbi,
                RootTranslationRegister::RiscV64Satp,
                InterruptControllerKind::Plic,
                0x0C00_0000u64,
            ),
        ];

        let regions = sample_regions();
        for (arch, fw, root_reg, irq_kind, irq_base) in cases {
            let req = EarlyBootRequest {
                arch,
                firmware: fw,
                boot_mode: AbantoBootMode::HeadlessMode,
                memory_map_phys: 0x0020_0000,
                logical_cpu_hint: 4,
                platform_table_phys: 0x0008_0000,
                framebuffer_phys: 0,
                framebuffer_dims: 0,
                irq_controller_phys: irq_base,
                irq_secondary_phys: 0,
                max_irq_lines: 256,
                interrupts_masked_on_entry: true,
                kernel_envelope: sample_kernel_env(),
                kernel_image_bytes: 32 + 4096 + 64,
            };
            let plan = prepare_boot_plan(&req, &regions).expect("valid boot plan");
            assert_eq!(plan.memory_plan.root_register, root_reg);
            assert_eq!(plan.interrupt_plan.kind, irq_kind);
            assert_eq!(plan.descriptor.magic, ABANTO_BOOT_MAGIC);
            assert_eq!(plan.descriptor.reserved, 0);
            assert!(!plan.profile.loads_gui_aui8);
            assert!(plan.profile.loads_os_aos8);
        }
    }

    #[test]
    fn enforces_direct_gui_mode_framebuffer_and_os_free_flag() {
        let regions = sample_regions();
        let mut req = EarlyBootRequest {
            arch: AbantoArchId::AArch64,
            firmware: FirmwareProtocol::Uefi,
            boot_mode: AbantoBootMode::DirectGuiMode,
            memory_map_phys: 0x0020_0000,
            logical_cpu_hint: 8,
            platform_table_phys: 0x0008_0000,
            framebuffer_phys: 0,
            framebuffer_dims: 0,
            irq_controller_phys: 0x0800_0000,
            irq_secondary_phys: 0x0801_0000,
            max_irq_lines: 256,
            interrupts_masked_on_entry: true,
            kernel_envelope: sample_kernel_env(),
            kernel_image_bytes: 32 + 4096 + 64,
        };
        assert_eq!(prepare_boot_plan(&req, &regions), Err(AbantoKernelError::InvalidState));

        req.framebuffer_phys = 0x5000_0000;
        req.framebuffer_dims = (1920u64 << 32) | 1080u64;
        let plan = prepare_boot_plan(&req, &regions).expect("direct gui plan valid");
        assert!(!plan.profile.loads_os_aos8);
        assert!(plan.profile.loads_gui_aui8);
        assert_eq!(plan.abbt.validate(), Ok(()));
        let wire = plan.abbt.to_le_bytes();
        assert_eq!(wire.len(), 32);
        assert_eq!(AbbtHandoff::from_le_bytes(wire), plan.abbt);
        assert_eq!(plan.abbt.flags & ABBT_FLAG_LOAD_AOS8, 0);
        assert_ne!(plan.abbt.flags & ABBT_FLAG_LOAD_AUI8, 0);

        // Mode 4 ABBT with AOS8 flag forced on must be rejected.
        let mut bad_abbt = plan.abbt;
        bad_abbt.flags |= ABBT_FLAG_LOAD_AOS8;
        assert_eq!(bad_abbt.validate(), Err(AbantoKernelError::CapabilityDenied));
    }

    #[test]
    fn rejects_unmasked_interrupts_or_non_akb8_kernel_envelope() {
        let regions = sample_regions();
        let bad_irq = EarlyBootRequest {
            arch: AbantoArchId::X86_64,
            firmware: FirmwareProtocol::Uefi,
            boot_mode: AbantoBootMode::MinimalKernel,
            memory_map_phys: 0x0020_0000,
            logical_cpu_hint: 1,
            platform_table_phys: 0,
            framebuffer_phys: 0,
            framebuffer_dims: 0,
            irq_controller_phys: 0xFEE0_0000,
            irq_secondary_phys: 0,
            max_irq_lines: 256,
            interrupts_masked_on_entry: false,
            kernel_envelope: sample_kernel_env(),
            kernel_image_bytes: 32 + 4096 + 64,
        };
        assert_eq!(prepare_boot_plan(&bad_irq, &regions), Err(AbantoKernelError::InvalidState));

        let mut bad_env = bad_irq;
        bad_env.interrupts_masked_on_entry = true;
        bad_env.kernel_envelope = AbantoEnvelope8::new(
            AbantoArtifact8Kind::OsAos8,
            ENV8_ARCH_ALL,
            ENV8_FLAG_HEADLESS_OK,
            ABANTO_KERNEL_ABI_MINOR,
            4096,
            32 + 4096,
            64,
        );
        assert_eq!(prepare_boot_plan(&bad_env, &regions), Err(AbantoKernelError::InvalidArgument));
    }
}
