// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Multi-Architecture Backend — RISC-V 64)
// Environment: #![no_std], zero unsafe, zero alloc

//! `RISC-V 64` Multi-Architecture Backend contract:
//! - Higher-half layout constants synced strictly with `arch/riscv64/linker.ld`
//! - `satp` CSR encoder (`Bare`/`Sv39`/`Sv48`/`Sv57`) & PTE flag encoder enforcing `W^X`
//! - `PLIC`/`AIA` register offsets and interrupt claim/complete state contract
//! - OpenSBI S-mode entry & syscall register convention (`ecall`, `a7`/`a0..a5`)

use abanto_kernel_abi::{AbantoArtifact8Kind, AbantoArchId, AbantoKernelError};

use crate::hal::{
    ArchDescriptor, FirmwareKind, PageGranule, GRANULE_FLAG_4K, GRANULE_FLAG_NOMMU,
};
use crate::kernel_core::paging::{
    PageMappingSpec, PAGE_PERM_DEVICE, PAGE_PERM_EXEC, PAGE_PERM_READ, PAGE_PERM_USER,
    PAGE_PERM_WRITE,
};

/// Canonical descriptor for the unified `RISC-V 64` backend.
pub const RISCV64_DESCRIPTOR: ArchDescriptor = ArchDescriptor {
    arch_id: AbantoArchId::RiscV64,
    name: "riscv64",
    default_granule: PageGranule::K4,
    supported_granules_mask: GRANULE_FLAG_4K | GRANULE_FLAG_NOMMU,
    syscall_trap: "ecall",
    primary_firmware: FirmwareKind::OpenSbi,
    paging_modes: "Sv39/Sv48/Sv57",
    interrupt_controller: "PLIC/AIA",
    strict_alignment: true,
    portable_atomic_bits: 64,
};

/// Canonical higher-half virtual base template matching `arch/riscv64/linker.ld`.
pub const RISCV64_KERNEL_VIRT_BASE: u64 = 0xFFFF_FFC0_8020_0000;
/// Default OpenSBI payload physical load address matching `arch/riscv64/linker.ld`.
pub const RISCV64_KERNEL_PHYS_BASE: u64 = 0x8020_0000;
/// Default 64 KiB early boot stack size matching `arch/riscv64/linker.ld`.
pub const RISCV64_BOOT_STACK_BYTES: usize = 65_536;

/// `RISC-V 64` PTE flag: Valid.
pub const RV64_PTE_VALID: u64 = 1 << 0;
/// `RISC-V 64` PTE flag: Read.
pub const RV64_PTE_READ: u64 = 1 << 1;
/// `RISC-V 64` PTE flag: Write.
pub const RV64_PTE_WRITE: u64 = 1 << 2;
/// `RISC-V 64` PTE flag: Execute.
pub const RV64_PTE_EXEC: u64 = 1 << 3;
/// `RISC-V 64` PTE flag: User-mode accessible.
pub const RV64_PTE_USER: u64 = 1 << 4;
/// `RISC-V 64` PTE flag: Accessed.
pub const RV64_PTE_ACCESSED: u64 = 1 << 6;
/// `RISC-V 64` PTE flag: Dirty.
pub const RV64_PTE_DIRTY: u64 = 1 << 7;
/// `RISC-V 64` Svpbmt `IO` attribute bit (`bits 62:61 = 0b10`) for MMIO windows.
pub const RV64_PTE_PBMT_IO: u64 = 0b10 << 61;

/// `PLIC` register offset: Priority threshold base for S-mode context 0.
pub const RV64_PLIC_PRIORITY_BASE: u32 = 0x0000_0000;
/// `PLIC` register offset: Interrupt enable array base.
pub const RV64_PLIC_ENABLE_BASE: u32 = 0x0000_2000;
/// `PLIC` register offset: Context threshold/claim-complete base.
pub const RV64_PLIC_CONTEXT_BASE: u32 = 0x0020_0000;
/// Maximum standard external IRQ source ID supported by PLIC baseline.
pub const RV64_PLIC_MAX_SOURCE: u32 = 1023;

/// Supported `RISC-V 64` `satp.MODE` encodings.
#[repr(u64)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RiscV64SatpMode {
    /// No address translation (flat/NoMmu embedded target).
    Bare = 0,
    /// 39-bit 3-level virtual addressing.
    Sv39 = 8,
    /// 48-bit 4-level virtual addressing.
    Sv48 = 9,
    /// 57-bit 5-level virtual addressing.
    Sv57 = 10,
}

/// Encoded `RISC-V 64` `satp` supervisor translation CSR value.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RiscV64SatpValue(pub u64);

impl RiscV64SatpValue {
    /// Constructs a validated `satp` value from `mode`, `asid`, and 4 KiB-aligned root PPN.
    pub const fn new(
        mode: RiscV64SatpMode,
        asid: u16,
        root_phys: u64,
    ) -> Result<Self, AbantoKernelError> {
        if matches!(mode, RiscV64SatpMode::Bare) {
            return Ok(Self(0));
        }
        if root_phys == 0 || (root_phys & 0xFFF) != 0 {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        let ppn = root_phys >> 12;
        if ppn >= (1u64 << 44) {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let encoded = ((mode as u64) << 60) | ((asid as u64) << 44) | ppn;
        Ok(Self(encoded))
    }

    /// Extracts the physical base address of the root page table.
    #[inline]
    pub const fn root_phys(self) -> u64 {
        (self.0 & ((1u64 << 44) - 1)) << 12
    }

    /// Extracts the 16-bit ASID field.
    #[inline]
    pub const fn asid(self) -> u16 {
        ((self.0 >> 44) & 0xFFFF) as u16
    }

    /// Extracts the 4-bit `satp.MODE` discriminant.
    #[inline]
    pub const fn raw_mode(self) -> u64 {
        self.0 >> 60
    }
}

/// Encodes a validated [`PageMappingSpec`] into a `RISC-V 64` leaf PTE.
///
/// Strictly enforces `W^X`, user-space boundaries (`U`), and `AEP8` MMIO prohibition.
pub const fn encode_riscv64_pte(
    spec: &PageMappingSpec,
    owner_kind: AbantoArtifact8Kind,
) -> Result<u64, AbantoKernelError> {
    if let Err(err) = spec.validate(PageGranule::K4, owner_kind) {
        return Err(err);
    }
    if (spec.perms & PAGE_PERM_READ) == 0 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let ppn = (spec.phys_addr >> 12) & ((1u64 << 44) - 1);
    let mut entry = (ppn << 10) | RV64_PTE_VALID | RV64_PTE_READ | RV64_PTE_ACCESSED;
    if (spec.perms & PAGE_PERM_WRITE) != 0 {
        entry |= RV64_PTE_WRITE | RV64_PTE_DIRTY;
    }
    if (spec.perms & PAGE_PERM_EXEC) != 0 {
        entry |= RV64_PTE_EXEC;
    }
    if (spec.perms & PAGE_PERM_USER) != 0 {
        entry |= RV64_PTE_USER;
    }
    if (spec.perms & PAGE_PERM_DEVICE) != 0 {
        entry |= RV64_PTE_PBMT_IO;
    }
    Ok(entry)
}

/// Pure `#![no_std]` state model for a `RISC-V 64` `PLIC`/`AIA` controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlicState {
    /// Physical base address of the PLIC MMIO aperture.
    pub mmio_base: u64,
    /// True when S-mode external interrupts are enabled locally.
    pub local_irq_enabled: bool,
    /// Last completed external IRQ source ID.
    pub last_completed_source: u32,
}

impl PlicState {
    /// Constructs a validated, initially masked PLIC state.
    pub const fn new(mmio_base: u64) -> Result<Self, AbantoKernelError> {
        if mmio_base == 0 || (mmio_base & 0xFFF) != 0 {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        Ok(Self {
            mmio_base,
            local_irq_enabled: false,
            last_completed_source: 0,
        })
    }

    /// Validates and records completion of external PLIC source `source_id`.
    pub fn record_complete(&mut self, source_id: u32) -> Result<(), AbantoKernelError> {
        if source_id == 0 || source_id > RV64_PLIC_MAX_SOURCE {
            return Err(AbantoKernelError::InvalidArgument);
        }
        self.last_completed_source = source_id;
        Ok(())
    }
}

/// OpenSBI Timer extension identifier (`"TIME"`).
pub const RV64_SBI_EXT_TIME: u64 = 0x5449_4D45;
/// OpenSBI Hart State Management extension identifier (`"HSM"`).
pub const RV64_SBI_EXT_HSM: u64 = 0x4853_4D;
/// OpenSBI HSM `hart_start` function identifier.
pub const RV64_SBI_FID_HSM_START: u64 = 0;

/// Encodes `stvec` supervisor trap vector address (4-byte aligned, Direct=0 or Vectored=1).
pub const fn rv64_encode_stvec(handler_addr: u64, vectored: bool) -> Result<u64, AbantoKernelError> {
    if handler_addr == 0 || (handler_addr & 0x3) != 0 {
        return Err(AbantoKernelError::GranuleMismatch);
    }
    Ok(handler_addr | if vectored { 1u64 } else { 0u64 })
}

/// Validated `RISC-V 64` `SBI TIME` / `SSTC` timer scheduling request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rv64TimerConfig {
    /// Current monotonic `rdtime` counter reading.
    pub now_ticks: u64,
    /// Timer tick frequency (Hz).
    pub timebase_hz: u64,
    /// Requested one-shot interval in nanoseconds.
    pub interval_ns: u64,
}

impl Rv64TimerConfig {
    /// Computes the next deadline written to `stimecmp` or passed to `SBI set_timer`.
    pub const fn next_deadline(&self) -> Result<u64, AbantoKernelError> {
        if self.timebase_hz == 0 || self.interval_ns == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let delta =
            (self.timebase_hz as u128).saturating_mul(self.interval_ns as u128) / 1_000_000_000;
        if delta == 0 || delta > (u64::MAX as u128) {
            return Err(AbantoKernelError::InvalidArgument);
        }
        match self.now_ticks.checked_add(delta as u64) {
            Some(deadline) => Ok(deadline),
            None => Err(AbantoKernelError::InvalidArgument),
        }
    }
}

/// Validated `OpenSBI HSM hart_start` command for SMP secondary hart wakeup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rv64SbiHsmStart {
    /// SBI extension ID (`RV64_SBI_EXT_HSM`).
    pub eid: u64,
    /// SBI function ID (`RV64_SBI_FID_HSM_START`).
    pub fid: u64,
    /// Target hardware hart ID.
    pub hart_id: u64,
    /// Physical S-mode entry address (4-byte aligned).
    pub start_addr_phys: u64,
    /// Opaque argument forwarded in `a1`.
    pub opaque: u64,
}

impl Rv64SbiHsmStart {
    /// Constructs a validated `SBI HSM hart_start` request.
    pub const fn new(
        hart_id: u64,
        start_addr_phys: u64,
        opaque: u64,
    ) -> Result<Self, AbantoKernelError> {
        if start_addr_phys == 0 || (start_addr_phys & 0x3) != 0 {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        Ok(Self {
            eid: RV64_SBI_EXT_HSM,
            fid: RV64_SBI_FID_HSM_START,
            hart_id,
            start_addr_phys,
            opaque,
        })
    }
}

/// Canonical `RISC-V 64` OpenSBI S-mode `_start` entry via `core::arch::global_asm!`.
///
/// Active strictly on freestanding `target_os = "none"` builds so host `cargo test`
/// compiles cleanly on every platform.
#[cfg(all(target_os = "none", target_arch = "riscv64"))]
core::arch::global_asm!(
    ".section .text.boot, \"ax\"",
    ".global _start",
    ".extern abanto_kernel_entry",
    "_start:",
    "    csrci sstatus, 0x2",
    "    csrw sie, zero",
    "    j abanto_kernel_entry",
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_riscv64_satp_and_wx_pte_rules() {
        let satp = RiscV64SatpValue::new(RiscV64SatpMode::Sv39, 5, 0x8040_0000).expect("valid satp");
        assert_eq!(satp.raw_mode(), 8);
        assert_eq!(satp.asid(), 5);
        assert_eq!(satp.root_phys(), 0x8040_0000);

        let bare = RiscV64SatpValue::new(RiscV64SatpMode::Bare, 0, 0).expect("bare ok");
        assert_eq!(bare.raw_mode(), 0);

        let mmio = PageMappingSpec {
            virt_addr: 0x2000_0000,
            phys_addr: 0x0C00_0000,
            byte_len: 4096,
            perms: PAGE_PERM_READ | PAGE_PERM_WRITE | PAGE_PERM_USER | PAGE_PERM_DEVICE,
        };
        let pte = encode_riscv64_pte(&mmio, AbantoArtifact8Kind::DriverAdm8).expect("adm8 mmio ok");
        assert_ne!(pte & RV64_PTE_PBMT_IO, 0);
        assert_eq!(pte & RV64_PTE_EXEC, 0);

        assert_eq!(
            encode_riscv64_pte(&mmio, AbantoArtifact8Kind::PackageAep8),
            Err(AbantoKernelError::CapabilityDenied)
        );
    }

    #[test]
    fn validates_plic_source_completion_bounds() {
        let mut plic = PlicState::new(0x0C00_0000).expect("valid plic");
        assert_eq!(plic.record_complete(0), Err(AbantoKernelError::InvalidArgument));
        assert_eq!(plic.record_complete(10), Ok(()));
        assert_eq!(plic.last_completed_source, 10);
    }

    #[test]
    fn encodes_stvec_timer_deadline_and_sbi_hsm_start() {
        assert_eq!(rv64_encode_stvec(0x8020_1000, false), Ok(0x8020_1000));
        assert_eq!(rv64_encode_stvec(0x8020_1000, true), Ok(0x8020_1001));
        assert_eq!(rv64_encode_stvec(0x8020_1002, false), Err(AbantoKernelError::GranuleMismatch));

        let timer = Rv64TimerConfig {
            now_ticks: 1_000,
            timebase_hz: 10_000_000,
            interval_ns: 1_000_000,
        };
        assert_eq!(timer.next_deadline(), Ok(11_000));

        let start = Rv64SbiHsmStart::new(2, 0x8020_0000, 0x8200_0000).expect("hsm ok");
        assert_eq!(start.eid, RV64_SBI_EXT_HSM);
        assert_eq!(start.fid, RV64_SBI_FID_HSM_START);
        assert_eq!(Rv64SbiHsmStart::new(2, 0x8020_0001, 0), Err(AbantoKernelError::GranuleMismatch));
    }
}
