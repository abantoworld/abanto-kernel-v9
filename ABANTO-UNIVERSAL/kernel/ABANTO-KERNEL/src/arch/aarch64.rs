// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Multi-Architecture Backend — AArch64 / ARM64)
// Environment: #![no_std], zero unsafe, zero alloc

//! `AArch64` (ARM64) Multi-Architecture Backend contract:
//! - Higher-half layout constants synced strictly with `arch/aarch64/linker.ld`
//! - `TTBR0_EL1` / `TTBR1_EL1` VMSAv8 (`4K`/`16K`/`64K`) descriptor encoder enforcing `W^X`
//! - `GICv2`/`GICv3`/`GICv4` distributor/redistributor offsets and INTID state contract
//! - Early EL2-to-EL1 drop target policy & syscall register convention (`svc #0x41`, `x8`/`x0..x5`)

use abanto_kernel_abi::{AbantoArtifact8Kind, AbantoArchId, AbantoKernelError};

use crate::hal::{
    ArchDescriptor, FirmwareKind, PageGranule, GRANULE_FLAG_16K, GRANULE_FLAG_4K, GRANULE_FLAG_64K,
};
use crate::kernel_core::paging::{
    PageMappingSpec, PAGE_PERM_DEVICE, PAGE_PERM_EXEC, PAGE_PERM_READ, PAGE_PERM_USER,
    PAGE_PERM_WRITE,
};

/// Canonical descriptor for the unified `AArch64` backend.
pub const AARCH64_DESCRIPTOR: ArchDescriptor = ArchDescriptor {
    arch_id: AbantoArchId::AArch64,
    name: "aarch64",
    default_granule: PageGranule::K4,
    supported_granules_mask: GRANULE_FLAG_4K | GRANULE_FLAG_16K | GRANULE_FLAG_64K,
    syscall_trap: "svc #0x41",
    primary_firmware: FirmwareKind::Uefi,
    paging_modes: "VMSAv8 4K/16K/64K",
    interrupt_controller: "GICv2/v3/v4",
    strict_alignment: true,
    portable_atomic_bits: 64,
};

/// Canonical higher-half virtual base matching `arch/aarch64/linker.ld`.
pub const AARCH64_KERNEL_VIRT_BASE: u64 = 0xFFFF_0000_4008_0000;
/// Physical load offset template matching `arch/aarch64/linker.ld`.
pub const AARCH64_KERNEL_PHYS_BASE: u64 = 0x4008_0000;
/// Default 64 KiB early boot stack size matching `arch/aarch64/linker.ld`.
pub const AARCH64_BOOT_STACK_BYTES: usize = 65_536;

/// VMSAv8 page descriptor bits: Valid + Page entry (`0b11`).
pub const ARM64_PTE_VALID_PAGE: u64 = 0b11;
/// VMSAv8 MAIR attribute index for Normal cacheable memory (`AttrIdx = 0`).
pub const ARM64_PTE_ATTR_NORMAL: u64 = 0 << 2;
/// VMSAv8 MAIR attribute index for Device-nGnRE MMIO memory (`AttrIdx = 1`).
pub const ARM64_PTE_ATTR_DEVICE: u64 = 1 << 2;
/// VMSAv8 `AP[1]` bit: User (EL0) accessible.
pub const ARM64_PTE_AP_USER: u64 = 1 << 6;
/// VMSAv8 `AP[2]` bit: Read-only when set, Read-Write when clear.
pub const ARM64_PTE_AP_RDONLY: u64 = 1 << 7;
/// VMSAv8 Inner-Shareable (`SH = 0b11`).
pub const ARM64_PTE_SH_INNER: u64 = 0b11 << 8;
/// VMSAv8 Access Flag (`AF`, bit 10).
pub const ARM64_PTE_ACCESS_FLAG: u64 = 1 << 10;
/// VMSAv8 Privileged Execute-Never (`PXN`, bit 53).
pub const ARM64_PTE_PXN: u64 = 1 << 53;
/// VMSAv8 Unprivileged Execute-Never (`UXN`, bit 54).
pub const ARM64_PTE_UXN: u64 = 1 << 54;
/// VMSAv8 physical address mask covering bits `12..47`.
pub const ARM64_PTE_ADDR_MASK: u64 = 0x0000_FFFF_FFFF_F000;

/// GIC Distributor (`GICD`) register offset: Control Register (`CTLR`).
pub const ARM64_GICD_CTLR: u32 = 0x0000;
/// GIC Distributor (`GICD`) register offset: Interrupt Set-Enable Register 0 (`ISENABLER0`).
pub const ARM64_GICD_ISENABLER0: u32 = 0x0100;
/// GICv3 Redistributor (`GICR`) stride per core (128 KiB).
pub const ARM64_GICR_CORE_STRIDE: u64 = 0x0002_0000;
/// Highest supported SPI INTID in GICv2/v3 architectural baseline.
pub const ARM64_GIC_MAX_INTID: u32 = 1019;

/// Encoded `TTBR0_EL1` translation table base register with optional ASID.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arm64Ttbr0Value(pub u64);

impl Arm64Ttbr0Value {
    /// Constructs a validated `TTBR0_EL1` value aligned to `granule`.
    pub const fn new(
        root_phys: u64,
        asid: u16,
        granule: PageGranule,
    ) -> Result<Self, AbantoKernelError> {
        if matches!(granule, PageGranule::NoMmu) {
            return Err(AbantoKernelError::UnsupportedArch);
        }
        if root_phys == 0 || !granule.is_aligned(root_phys) || (root_phys & !ARM64_PTE_ADDR_MASK) != 0
        {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        Ok(Self(((asid as u64) << 48) | (root_phys & ARM64_PTE_ADDR_MASK)))
    }

    /// Extracts the root translation table physical address.
    #[inline]
    pub const fn root_phys(self) -> u64 {
        self.0 & ARM64_PTE_ADDR_MASK
    }

    /// Extracts the 16-bit hardware ASID tag.
    #[inline]
    pub const fn asid(self) -> u16 {
        (self.0 >> 48) as u16
    }
}

/// Encodes a validated [`PageMappingSpec`] into a VMSAv8 leaf page descriptor.
///
/// Strictly enforces `W^X` (`PXN`/`UXN` never cleared on writable mappings),
/// user-space isolation (`AP[1]`), and `AEP8` MMIO prohibition.
pub const fn encode_arm64_pte(
    spec: &PageMappingSpec,
    granule: PageGranule,
    owner_kind: AbantoArtifact8Kind,
) -> Result<u64, AbantoKernelError> {
    if matches!(granule, PageGranule::NoMmu) {
        return Err(AbantoKernelError::UnsupportedArch);
    }
    if let Err(err) = spec.validate(granule, owner_kind) {
        return Err(err);
    }
    if (spec.perms & PAGE_PERM_READ) == 0 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let mut entry = (spec.phys_addr & ARM64_PTE_ADDR_MASK)
        | ARM64_PTE_VALID_PAGE
        | ARM64_PTE_ACCESS_FLAG
        | ARM64_PTE_SH_INNER;

    if (spec.perms & PAGE_PERM_DEVICE) != 0 {
        entry |= ARM64_PTE_ATTR_DEVICE;
    } else {
        entry |= ARM64_PTE_ATTR_NORMAL;
    }
    if (spec.perms & PAGE_PERM_USER) != 0 {
        entry |= ARM64_PTE_AP_USER;
    }
    if (spec.perms & PAGE_PERM_WRITE) == 0 {
        entry |= ARM64_PTE_AP_RDONLY;
    }
    if (spec.perms & PAGE_PERM_EXEC) == 0 {
        entry |= ARM64_PTE_PXN | ARM64_PTE_UXN;
    } else if (spec.perms & PAGE_PERM_USER) != 0 {
        // User-executable code must remain Privileged Execute-Never (PXN).
        entry |= ARM64_PTE_PXN;
    } else {
        // Kernel-executable code must remain Unprivileged Execute-Never (UXN).
        entry |= ARM64_PTE_UXN;
    }
    Ok(entry)
}

/// Pure `#![no_std]` state model for an `AArch64` `GICv2`/`GICv3`/`GICv4` controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GicState {
    /// Physical base address of the GIC Distributor (`GICD`).
    pub gicd_base: u64,
    /// Physical base address of the GIC Redistributor (`GICR`) or CPU interface (`GICC`).
    pub gicr_or_gicc_base: u64,
    /// Architecture revision (`2`, `3`, or `4`).
    pub version: u8,
    /// True when local core IRQ delivery is unmasked.
    pub local_irq_enabled: bool,
    /// Last INTID acknowledged via EOI.
    pub last_eoi_intid: u32,
}

impl GicState {
    /// Constructs a validated, initially masked GIC state.
    pub const fn new(
        gicd_base: u64,
        gicr_or_gicc_base: u64,
        version: u8,
    ) -> Result<Self, AbantoKernelError> {
        if gicd_base == 0 || gicr_or_gicc_base == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if (gicd_base & 0xFFF) != 0 || (gicr_or_gicc_base & 0xFFF) != 0 {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        if version < 2 || version > 4 {
            return Err(AbantoKernelError::UnsupportedArch);
        }
        Ok(Self {
            gicd_base,
            gicr_or_gicc_base,
            version,
            local_irq_enabled: false,
            last_eoi_intid: 0,
        })
    }

    /// Validates and records EOI completion for GIC interrupt `intid`.
    pub fn record_eoi(&mut self, intid: u32) -> Result<(), AbantoKernelError> {
        if intid > ARM64_GIC_MAX_INTID {
            return Err(AbantoKernelError::InvalidArgument);
        }
        self.last_eoi_intid = intid;
        Ok(())
    }
}

/// Canonical `MAIR_EL1` value: `AttrIdx 0 = Normal WBWA (0xFF)`, `AttrIdx 1 = Device-nGnRE (0x04)`.
pub const ARM64_MAIR_EL1_VALUE: u64 = 0x0000_0000_0000_04FF;
/// `PSCI` 64-bit `CPU_ON` SMC/HVC function identifier for SMP secondary core wakeup.
pub const ARM64_PSCI_CPU_ON_64: u64 = 0xC400_0003;
/// Architectural required alignment for `VBAR_EL1` exception vector table (2 KiB).
pub const ARM64_VBAR_EL1_ALIGN: u64 = 2048;

/// Encodes `TCR_EL1` `T0SZ`/`T1SZ` (`48-bit VA => 16`) and granule selector (`TG0`/`TG1`).
pub const fn arm64_encode_tcr_el1(granule: PageGranule) -> Result<u64, AbantoKernelError> {
    let (tg0, tg1) = match granule {
        PageGranule::K4 => (0b00u64, 0b10u64),
        PageGranule::K16 => (0b10u64, 0b01u64),
        PageGranule::K64 => (0b01u64, 0b11u64),
        PageGranule::NoMmu => return Err(AbantoKernelError::UnsupportedArch),
    };
    // T0SZ=16 (bits 0..5), T1SZ=16 (bits 16..21), TG0 (bits 14..15), TG1 (bits 30..31).
    Ok(16u64 | (tg0 << 14) | (16u64 << 16) | (tg1 << 30))
}

/// Validated `AArch64` Generic Timer configuration (`CNTP_CTL_EL0` / `CNTP_TVAL_EL0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arm64GenericTimerConfig {
    /// Counter frequency reported by `CNTFRQ_EL0` (Hz).
    pub freq_hz: u64,
    /// Target tick interval in nanoseconds.
    pub interval_ns: u64,
}

impl Arm64GenericTimerConfig {
    /// Computes the hardware `CNTP_TVAL_EL0` countdown value with overflow checking.
    pub const fn compute_tval(&self) -> Result<u64, AbantoKernelError> {
        if self.freq_hz == 0 || self.interval_ns == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let ticks = (self.freq_hz as u128).saturating_mul(self.interval_ns as u128) / 1_000_000_000;
        if ticks == 0 || ticks > (u32::MAX as u128) {
            return Err(AbantoKernelError::InvalidArgument);
        }
        Ok(ticks as u64)
    }
}

/// Validated `PSCI CPU_ON` argument bundle for secondary core bring-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arm64PsciCpuOn {
    /// Function ID (`ARM64_PSCI_CPU_ON_64`).
    pub func_id: u64,
    /// Target CPU `MPIDR_EL1` affinity value.
    pub target_mpidr: u64,
    /// Physical entry address (4-byte aligned).
    pub entry_phys: u64,
    /// Opaque context ID passed to secondary core in `x0`.
    pub context_id: u64,
}

impl Arm64PsciCpuOn {
    /// Constructs a validated `PSCI CPU_ON` wakeup command.
    pub const fn new(
        target_mpidr: u64,
        entry_phys: u64,
        context_id: u64,
    ) -> Result<Self, AbantoKernelError> {
        if entry_phys == 0 || (entry_phys & 0x3) != 0 {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        Ok(Self {
            func_id: ARM64_PSCI_CPU_ON_64,
            target_mpidr,
            entry_phys,
            context_id,
        })
    }
}

/// Canonical `AArch64` bare-metal `_start` stub with `EL2 -> EL1` drop via `core::arch::global_asm!`.
///
/// Active strictly on freestanding `target_os = "none"` builds so host `cargo test`
/// compiles cleanly on every platform.
#[cfg(all(target_os = "none", target_arch = "aarch64"))]
core::arch::global_asm!(
    ".section .text.boot, \"ax\"",
    ".global _start",
    ".extern abanto_kernel_entry",
    "_start:",
    "    msr daifset, #0xF",
    "    mrs x9, CurrentEL",
    "    lsr x9, x9, #2",
    "    cmp x9, #2",
    "    b.ne .abanto_el1_ready",
    "    mov x10, #(1 << 31)",
    "    msr hcr_el2, x10",
    "    mov x10, #0x3C5",
    "    msr spsr_el2, x10",
    "    adr x10, .abanto_el1_ready",
    "    msr elr_el2, x10",
    "    eret",
    ".abanto_el1_ready:",
    "    b abanto_kernel_entry",
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_arm64_ttbr0_and_vmsav8_wx_rules() {
        let ttbr = Arm64Ttbr0Value::new(0x4020_0000, 12, PageGranule::K64).expect("valid ttbr0");
        assert_eq!(ttbr.root_phys(), 0x4020_0000);
        assert_eq!(ttbr.asid(), 12);
        assert_eq!(
            Arm64Ttbr0Value::new(0x4020_1000, 1, PageGranule::K64),
            Err(AbantoKernelError::GranuleMismatch)
        );

        let user_rx = PageMappingSpec {
            virt_addr: 0x10_0000,
            phys_addr: 0x4100_0000,
            byte_len: 65_536,
            perms: PAGE_PERM_READ | PAGE_PERM_EXEC | PAGE_PERM_USER,
        };
        let pte = encode_arm64_pte(&user_rx, PageGranule::K64, AbantoArtifact8Kind::GuiAui8)
            .expect("user rx ok");
        assert_ne!(pte & ARM64_PTE_AP_RDONLY, 0);
        assert_ne!(pte & ARM64_PTE_AP_USER, 0);
        assert_ne!(pte & ARM64_PTE_PXN, 0);
        assert_eq!(pte & ARM64_PTE_UXN, 0);

        let wx = PageMappingSpec {
            virt_addr: 0x20_0000,
            phys_addr: 0x4200_0000,
            byte_len: 65_536,
            perms: PAGE_PERM_READ | PAGE_PERM_WRITE | PAGE_PERM_EXEC | PAGE_PERM_USER,
        };
        assert_eq!(
            encode_arm64_pte(&wx, PageGranule::K64, AbantoArtifact8Kind::GuiAui8),
            Err(AbantoKernelError::CapabilityDenied)
        );
    }

    #[test]
    fn validates_gic_versions_and_intid_bounds() {
        let mut gic = GicState::new(0x0800_0000, 0x080A_0000, 3).expect("valid gicv3");
        assert_eq!(gic.record_eoi(30), Ok(()));
        assert_eq!(gic.record_eoi(1024), Err(AbantoKernelError::InvalidArgument));
        assert_eq!(GicState::new(0x0800_0000, 0x080A_0000, 1), Err(AbantoKernelError::UnsupportedArch));
    }

    #[test]
    fn encodes_tcr_el1_generic_timer_and_psci_cpu_on() {
        let tcr_4k = arm64_encode_tcr_el1(PageGranule::K4).expect("tcr 4k ok");
        assert_eq!(tcr_4k & 0x3F, 16);
        assert_eq!(arm64_encode_tcr_el1(PageGranule::NoMmu), Err(AbantoKernelError::UnsupportedArch));

        let timer = Arm64GenericTimerConfig {
            freq_hz: 62_500_000,
            interval_ns: 1_000_000,
        };
        assert_eq!(timer.compute_tval(), Ok(62_500));

        let wake = Arm64PsciCpuOn::new(1, 0x4008_0000, 1).expect("psci ok");
        assert_eq!(wake.func_id, ARM64_PSCI_CPU_ON_64);
        assert_eq!(Arm64PsciCpuOn::new(1, 0x4008_0001, 1), Err(AbantoKernelError::GranuleMismatch));
    }
}
