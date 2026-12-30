// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-kernel.akb` · AKB8 · Ring-0 · Tier 0, 1, 2, 4)
// Environment: #![no_std], zero unsafe, zero alloc

//! Architecture-neutral paging contract and strict `ADM8`/`AEP8` address-space
//! root isolation (`CR3` on `x86_64`, `TTBR0` on `AArch64`, `satp` on `RISC-V 64`).
//!
//! Guarantees:
//! - Strict `W^X` (no mapping may be simultaneously writable and executable).
//! - Every isolated Ring-3 domain (`AOS8`, `AUI8`, `ADM8`, `AEP8`) owns a distinct,
//!   non-zero, granule-aligned translation table root physical address.
//! - Zero address-space sharing between two `ADM8`/`AEP8` domains or with Ring-0.

use abanto_kernel_abi::{AbantoArtifact8Kind, AbantoKernelError};

use crate::hal::PageGranule;
use crate::kernel_core::domain::DomainId;

/// Maximum tracked isolated translation-table roots in static Ring-0 storage.
pub const MAX_ADDRESS_SPACES: usize = 32;

/// Page permission bit: readable mapping.
pub const PAGE_PERM_READ: u32 = 1 << 0;
/// Page permission bit: writable mapping (mutually exclusive with `PAGE_PERM_EXEC`).
pub const PAGE_PERM_WRITE: u32 = 1 << 1;
/// Page permission bit: executable mapping (mutually exclusive with `PAGE_PERM_WRITE`).
pub const PAGE_PERM_EXEC: u32 = 1 << 2;
/// Page permission bit: Ring-3 user-accessible mapping.
pub const PAGE_PERM_USER: u32 = 1 << 3;
/// Page permission bit: device MMIO / uncached mapping (disallowed for `AEP8`).
pub const PAGE_PERM_DEVICE: u32 = 1 << 4;
/// Bitmask of all recognized mapping permission flags.
pub const PAGE_PERM_KNOWN_MASK: u32 =
    PAGE_PERM_READ | PAGE_PERM_WRITE | PAGE_PERM_EXEC | PAGE_PERM_USER | PAGE_PERM_DEVICE;

/// Architecture-neutral page mapping request validated prior to hardware table write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageMappingSpec {
    /// Virtual start address aligned to the active [`PageGranule`].
    pub virt_addr: u64,
    /// Physical backing start address aligned to the active [`PageGranule`].
    pub phys_addr: u64,
    /// Length in bytes (non-zero multiple of the active [`PageGranule`]).
    pub byte_len: u64,
    /// Permission mask (`PAGE_PERM_*`).
    pub perms: u32,
}

impl PageMappingSpec {
    /// Validates `W^X`, overflow, known permission bits, granule alignment, and
    /// artifact privilege rules (e.g., `AEP8` packages cannot map device MMIO).
    pub const fn validate(
        &self,
        granule: PageGranule,
        owner_kind: AbantoArtifact8Kind,
    ) -> Result<(), AbantoKernelError> {
        if self.byte_len == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if (self.perms & !PAGE_PERM_KNOWN_MASK) != 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        // Strict W^X invariant: writable + executable mappings are unconditionally denied.
        if (self.perms & PAGE_PERM_WRITE) != 0 && (self.perms & PAGE_PERM_EXEC) != 0 {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        // Check arithmetic overflow on both virtual and physical ranges.
        if self.virt_addr.checked_add(self.byte_len).is_none()
            || self.phys_addr.checked_add(self.byte_len).is_none()
        {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if !granule.is_aligned(self.virt_addr)
            || !granule.is_aligned(self.phys_addr)
            || !granule.is_aligned(self.byte_len)
        {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        // Ring-3 isolated artifacts must always stay in user space; AEP8 may never map MMIO.
        if owner_kind.is_ring3_isolated() && (self.perms & PAGE_PERM_USER) == 0 {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        if matches!(owner_kind, AbantoArtifact8Kind::PackageAep8)
            && (self.perms & PAGE_PERM_DEVICE) != 0
        {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        Ok(())
    }
}

/// Hardware-neutral isolated address-space root descriptor (`CR3` / `TTBR0` / `satp`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsolatedAddressSpace {
    /// Owning protection domain.
    pub domain: DomainId,
    /// Canonical artifact class executing inside this root.
    pub artifact_kind: AbantoArtifact8Kind,
    /// Physical base address of the root translation table (`CR3` value on `x86_64`).
    pub root_table_phys: u64,
    /// Active PCID / ASID tag (0 reserved for Ring-0 kernel).
    pub asid: u16,
    /// Slot occupancy flag.
    pub active: bool,
}

impl IsolatedAddressSpace {
    const fn empty() -> Self {
        Self {
            domain: DomainId::KERNEL,
            artifact_kind: AbantoArtifact8Kind::PackageAep8,
            root_table_phys: 0,
            asid: 0,
            active: false,
        }
    }
}

/// Fixed-capacity registry guaranteeing unique CR3/TTBR0/satp isolation per `ADM8`/`AEP8` domain.
#[derive(Clone, Copy, Debug)]
pub struct AddressSpaceRegistry {
    slots: [IsolatedAddressSpace; MAX_ADDRESS_SPACES],
    kernel_root_phys: u64,
    granule: PageGranule,
    next_asid: u16,
}

impl AddressSpaceRegistry {
    /// Initializes the registry anchored to the Ring-0 `AKB8` root page table.
    pub const fn new(kernel_root_phys: u64, granule: PageGranule) -> Self {
        Self {
            slots: [IsolatedAddressSpace::empty(); MAX_ADDRESS_SPACES],
            kernel_root_phys,
            granule,
            next_asid: 1,
        }
    }

    /// Registers a strictly unique isolated root page table for a Ring-3 domain.
    ///
    /// Rejects reusing the Ring-0 root, reusing another domain's root (`CR3`),
    /// misaligned root pointers, or duplicate domain registrations.
    pub fn bind_isolated_root(
        &mut self,
        domain: DomainId,
        artifact_kind: AbantoArtifact8Kind,
        root_table_phys: u64,
    ) -> Result<u16, AbantoKernelError> {
        if domain == DomainId::KERNEL || !artifact_kind.is_ring3_isolated() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if root_table_phys == 0 || root_table_phys == self.kernel_root_phys {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        if !self.granule.is_aligned(root_table_phys) {
            return Err(AbantoKernelError::GranuleMismatch);
        }

        let mut free_idx = None;
        let mut i = 0usize;
        while i < MAX_ADDRESS_SPACES {
            let s = self.slots[i];
            if s.active {
                if s.root_table_phys == root_table_phys || s.domain == domain {
                    return Err(AbantoKernelError::CapabilityDenied);
                }
            } else if free_idx.is_none() {
                free_idx = Some(i);
            }
            i += 1;
        }

        let idx = free_idx.ok_or(AbantoKernelError::OutOfMemory)?;
        let asid = self.next_asid;
        self.next_asid = self.next_asid.wrapping_add(1).max(1);
        self.slots[idx] = IsolatedAddressSpace {
            domain,
            artifact_kind,
            root_table_phys,
            asid,
            active: true,
        };
        Ok(asid)
    }

    /// Verifies that two distinct domains never share the same hardware CR3/root table.
    pub fn is_isolated(&self, a: DomainId, b: DomainId) -> bool {
        if a == b {
            return false;
        }
        let Some(root_a) = self.root_for(a) else {
            return false;
        };
        let Some(root_b) = self.root_for(b) else {
            return false;
        };
        root_a != root_b
            && root_a != self.kernel_root_phys
            && root_b != self.kernel_root_phys
    }

    /// Looks up the active physical root table (`CR3`/`TTBR0`/`satp`) for `domain`.
    pub fn root_for(&self, domain: DomainId) -> Option<u64> {
        if domain == DomainId::KERNEL {
            return Some(self.kernel_root_phys);
        }
        let mut i = 0usize;
        while i < MAX_ADDRESS_SPACES {
            let s = self.slots[i];
            if s.active && s.domain == domain {
                return Some(s.root_table_phys);
            }
            i += 1;
        }
        None
    }

    /// Releases the isolated address-space binding when a domain terminates.
    pub fn release_domain(&mut self, domain: DomainId) -> Result<(), AbantoKernelError> {
        let mut i = 0usize;
        while i < MAX_ADDRESS_SPACES {
            if self.slots[i].active && self.slots[i].domain == domain {
                self.slots[i].active = false;
                self.slots[i].root_table_phys = 0;
                return Ok(());
            }
            i += 1;
        }
        Err(AbantoKernelError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_wx_and_adm8_aep8_cr3_isolation() {
        let mut reg = AddressSpaceRegistry::new(0x0010_0000, PageGranule::K4);
        assert!(reg
            .bind_isolated_root(DomainId(2), AbantoArtifact8Kind::DriverAdm8, 0x0020_0000)
            .is_ok());
        // Sharing the same CR3 root across ADM8 and AEP8 must fail.
        assert_eq!(
            reg.bind_isolated_root(DomainId(3), AbantoArtifact8Kind::PackageAep8, 0x0020_0000),
            Err(AbantoKernelError::CapabilityDenied)
        );
        // Reusing Ring-0 kernel CR3 must fail.
        assert_eq!(
            reg.bind_isolated_root(DomainId(3), AbantoArtifact8Kind::PackageAep8, 0x0010_0000),
            Err(AbantoKernelError::CapabilityDenied)
        );
        assert!(reg
            .bind_isolated_root(DomainId(3), AbantoArtifact8Kind::PackageAep8, 0x0030_0000)
            .is_ok());
        assert!(reg.is_isolated(DomainId(2), DomainId(3)));

        // W^X violation must fail.
        let wx = PageMappingSpec {
            virt_addr: 0x40_0000,
            phys_addr: 0x50_0000,
            byte_len: 4096,
            perms: PAGE_PERM_READ | PAGE_PERM_WRITE | PAGE_PERM_EXEC | PAGE_PERM_USER,
        };
        assert_eq!(
            wx.validate(PageGranule::K4, AbantoArtifact8Kind::PackageAep8),
            Err(AbantoKernelError::CapabilityDenied)
        );
        // AEP8 cannot map device MMIO; ADM8 can.
        let mmio = PageMappingSpec {
            virt_addr: 0x80_0000,
            phys_addr: 0xFE00_0000,
            byte_len: 4096,
            perms: PAGE_PERM_READ | PAGE_PERM_WRITE | PAGE_PERM_USER | PAGE_PERM_DEVICE,
        };
        assert_eq!(
            mmio.validate(PageGranule::K4, AbantoArtifact8Kind::PackageAep8),
            Err(AbantoKernelError::CapabilityDenied)
        );
        assert_eq!(
            mmio.validate(PageGranule::K4, AbantoArtifact8Kind::DriverAdm8),
            Ok(())
        );
    }
}
