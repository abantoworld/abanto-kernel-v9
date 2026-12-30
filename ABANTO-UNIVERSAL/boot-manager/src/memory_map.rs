// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-boot-manager (Hardware Bootstrap Layer)
// Environment: #![no_std], zero unsafe, zero alloc

//! Early physical memory-map normalization and architecture root-table sizing
//! (`CR3` on `x86_64`, `TTBR0` on `AArch64`, `satp` on `RISC-V 64`).

use abanto_kernel_abi::{AbantoArchId, AbantoKernelError, AbantoMemoryKind, AbantoMemoryRegion};

/// Maximum physical memory segments accepted in the fixed early bootstrap table.
pub const MAX_BOOT_MEMORY_REGIONS: usize = 64;

/// Architecture-neutral hardware translation register selected by early init.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootTranslationRegister {
    /// `x86_64` `CR3` 4-level/5-level paging root register.
    X86Cr3 = 1,
    /// `AArch64` `TTBR0_EL1` / `TTBR1_EL1` VMSAv8 translation table base registers.
    Arm64Ttbr0 = 2,
    /// `RISC-V 64` `satp` (`Sv39`/`Sv48`/`Sv57`) supervisor address translation CSR.
    RiscV64Satp = 3,
}

/// Early virtual memory mapping plan handed from `boot-manager` to `abanto-kernel.akb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EarlyMemoryPlan {
    /// Root translation register for the active CPU ISA.
    pub root_register: RootTranslationRegister,
    /// Base translation granule in bytes (`4096`, `16384`, or `65536`).
    pub granule_bytes: u64,
    /// Canonical higher-half virtual load base matching the architecture `linker.ld`.
    pub kernel_virt_base: u64,
    /// Physical load base matching the architecture `linker.ld`.
    pub kernel_phys_base: u64,
    /// Total validated usable physical bytes discovered across firmware segments.
    pub usable_bytes: u64,
    /// Total reserved/kernel/framebuffer physical bytes discovered.
    pub protected_bytes: u64,
    /// Count of accepted firmware regions.
    pub region_count: u32,
}

/// Returns the canonical higher-half `(virt_base, phys_base, granule_bytes, root_reg)`
/// synced strictly with `kernel/ABANTO-KERNEL/arch/{x86_64,aarch64,riscv64}/linker.ld`.
#[inline]
pub const fn arch_memory_layout(arch: AbantoArchId) -> (u64, u64, u64, RootTranslationRegister) {
    match arch {
        AbantoArchId::X86_64 => (
            0xFFFF_FFFF_8000_0000,
            0x0010_0000,
            4096,
            RootTranslationRegister::X86Cr3,
        ),
        AbantoArchId::AArch64 => (
            0xFFFF_0000_4008_0000,
            0x4008_0000,
            4096,
            RootTranslationRegister::Arm64Ttbr0,
        ),
        AbantoArchId::RiscV64 => (
            0xFFFF_FFC0_8020_0000,
            0x8020_0000,
            4096,
            RootTranslationRegister::RiscV64Satp,
        ),
    }
}

/// Validates firmware memory segments for overflow, overlap, and alignment,
/// producing an [`EarlyMemoryPlan`] without allocating heap memory.
pub fn build_early_memory_plan(
    arch: AbantoArchId,
    regions: &[AbantoMemoryRegion],
) -> Result<EarlyMemoryPlan, AbantoKernelError> {
    if regions.is_empty() || regions.len() > MAX_BOOT_MEMORY_REGIONS {
        return Err(AbantoKernelError::InvalidArgument);
    }

    let (kernel_virt_base, kernel_phys_base, granule_bytes, root_register) =
        arch_memory_layout(arch);
    let align_mask = granule_bytes - 1;

    let mut usable_bytes = 0u64;
    let mut protected_bytes = 0u64;
    let mut i = 0usize;
    while i < regions.len() {
        let r = regions[i];
        if r.byte_len == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let end_i = r
            .phys_start
            .checked_add(r.byte_len)
            .ok_or(AbantoKernelError::InvalidArgument)?;

        if r.kind == (AbantoMemoryKind::Usable as u32) {
            if (r.phys_start & align_mask) != 0 || (r.byte_len & align_mask) != 0 {
                return Err(AbantoKernelError::GranuleMismatch);
            }
            usable_bytes = usable_bytes
                .checked_add(r.byte_len)
                .ok_or(AbantoKernelError::InvalidArgument)?;
        } else if matches!(
            r.kind,
            x if x == (AbantoMemoryKind::BootReclaimable as u32)
                || x == (AbantoMemoryKind::PlatformReserved as u32)
                || x == (AbantoMemoryKind::KernelImage as u32)
                || x == (AbantoMemoryKind::Framebuffer as u32)
                || x == (AbantoMemoryKind::Defective as u32)
        ) {
            protected_bytes = protected_bytes
                .checked_add(r.byte_len)
                .ok_or(AbantoKernelError::InvalidArgument)?;
        } else {
            return Err(AbantoKernelError::InvalidArgument);
        }

        // Pairwise non-overlap check (bounded by MAX_BOOT_MEMORY_REGIONS == 64).
        let mut j = i + 1;
        while j < regions.len() {
            let o = regions[j];
            let end_j = o
                .phys_start
                .checked_add(o.byte_len)
                .ok_or(AbantoKernelError::InvalidArgument)?;
            if r.phys_start < end_j && o.phys_start < end_i {
                return Err(AbantoKernelError::InvalidArgument);
            }
            j += 1;
        }
        i += 1;
    }

    if usable_bytes == 0 {
        return Err(AbantoKernelError::OutOfMemory);
    }

    Ok(EarlyMemoryPlan {
        root_register,
        granule_bytes,
        kernel_virt_base,
        kernel_phys_base,
        usable_bytes,
        protected_bytes,
        region_count: regions.len() as u32,
    })
}
