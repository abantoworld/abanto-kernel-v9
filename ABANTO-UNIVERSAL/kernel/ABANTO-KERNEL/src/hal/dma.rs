// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 2 HAL — Bounded DMA Window Manager)
// Environment: #![no_std], zero unsafe, zero alloc

//! Capability-gated, granule-aligned DMA buffer window tracking for isolated drivers.
//!
//! Ensures drivers operating inside `ABANTO-DRIVERS` never program unchecked raw
//! physical pointers directly into PCIe/SoC peripherals.

use abanto_driver_api::{AbantoDmaBufferDesc, AbantoDmaDirection};
use abanto_ipc_protocol::AbantoCapToken;
use abanto_kernel_abi::AbantoKernelError;

use crate::hal::PageGranule;
use crate::kernel_core::domain::DomainId;

/// Maximum concurrent DMA buffer windows tracked by the static HAL table.
pub const MAX_DMA_WINDOWS: usize = 32;

/// Tracked DMA window entry bound to a specific isolated driver domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DmaWindowEntry {
    /// Owning driver protection domain.
    pub owner: DomainId,
    /// Validated contract descriptor shared with the driver.
    pub desc: AbantoDmaBufferDesc,
    /// True when the slot is active.
    pub active: bool,
}

impl DmaWindowEntry {
    const fn empty() -> Self {
        Self {
            owner: DomainId::KERNEL,
            desc: AbantoDmaBufferDesc {
                io_addr: 0,
                byte_len: 0,
                window_cap: AbantoCapToken::EMPTY,
                direction: AbantoDmaDirection::ToDevice as u8,
                reserved: [0u8; 7],
            },
            active: false,
        }
    }
}

/// Static, zero-heap DMA window registry enforcing granule alignment and ownership.
#[derive(Clone, Copy, Debug)]
pub struct DmaWindowTable {
    entries: [DmaWindowEntry; MAX_DMA_WINDOWS],
    granule: PageGranule,
}

impl DmaWindowTable {
    /// Creates an empty DMA window registry parameterized by the active [`PageGranule`].
    pub const fn new(granule: PageGranule) -> Self {
        Self {
            entries: [DmaWindowEntry::empty(); MAX_DMA_WINDOWS],
            granule,
        }
    }

    /// Registers a validated DMA window descriptor for `owner`.
    pub fn register(
        &mut self,
        owner: DomainId,
        desc: AbantoDmaBufferDesc,
    ) -> Result<usize, AbantoKernelError> {
        if desc.byte_len == 0 || desc.window_cap == AbantoCapToken::EMPTY {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if desc.direction > (AbantoDmaDirection::Bidirectional as u8) {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if desc.reserved != [0u8; 7] {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let end = desc
            .io_addr
            .checked_add(desc.byte_len)
            .ok_or(AbantoKernelError::InvalidArgument)?;
        if !self.granule.is_aligned(desc.io_addr) || !self.granule.is_aligned(desc.byte_len) {
            return Err(AbantoKernelError::GranuleMismatch);
        }

        // Prevent overlapping active DMA apertures across domains.
        let mut free_idx = None;
        let mut i = 0usize;
        while i < MAX_DMA_WINDOWS {
            let e = self.entries[i];
            if e.active {
                let e_end = e.desc.io_addr.saturating_add(e.desc.byte_len);
                if desc.io_addr < e_end && e.desc.io_addr < end {
                    return Err(AbantoKernelError::Busy);
                }
            } else if free_idx.is_none() {
                free_idx = Some(i);
            }
            i += 1;
        }

        let idx = free_idx.ok_or(AbantoKernelError::OutOfMemory)?;
        self.entries[idx] = DmaWindowEntry {
            owner,
            desc,
            active: true,
        };
        Ok(idx)
    }

    /// Revokes a DMA window owned by `caller` (or kernel).
    pub fn release(&mut self, caller: DomainId, slot: usize) -> Result<(), AbantoKernelError> {
        if slot >= MAX_DMA_WINDOWS || !self.entries[slot].active {
            return Err(AbantoKernelError::NotFound);
        }
        if caller != DomainId::KERNEL && self.entries[slot].owner != caller {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        self.entries[slot].active = false;
        Ok(())
    }

    /// Releases every DMA window owned by `domain` (e.g., on driver crash/restart).
    pub fn reclaim_domain(&mut self, domain: DomainId) -> usize {
        let mut freed = 0usize;
        let mut i = 0usize;
        while i < MAX_DMA_WINDOWS {
            if self.entries[i].active && self.entries[i].owner == domain {
                self.entries[i].active = false;
                freed += 1;
            }
            i += 1;
        }
        freed
    }

    /// Strictly checks whether `caller` holding `cap` may perform a DMA read/write
    /// across `[io_addr, io_addr + byte_len)`. Rejects cross-domain, revoked, overflow,
    /// wrong-direction, or out-of-bounds transfers with `CapabilityDenied`.
    pub fn check_dma_access(
        &self,
        caller: DomainId,
        cap: AbantoCapToken,
        io_addr: u64,
        byte_len: u64,
        is_write_to_device: bool,
    ) -> Result<(), AbantoKernelError> {
        if byte_len == 0 || cap == AbantoCapToken::EMPTY {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        let end = io_addr
            .checked_add(byte_len)
            .ok_or(AbantoKernelError::InvalidArgument)?;
        let mut i = 0usize;
        while i < MAX_DMA_WINDOWS {
            let e = self.entries[i];
            if e.active && e.owner == caller && e.desc.window_cap == cap {
                let win_end = e.desc.io_addr.saturating_add(e.desc.byte_len);
                let inside = io_addr >= e.desc.io_addr && end <= win_end;
                let dir_ok = if is_write_to_device {
                    e.desc.direction == (AbantoDmaDirection::ToDevice as u8)
                        || e.desc.direction == (AbantoDmaDirection::Bidirectional as u8)
                } else {
                    e.desc.direction == (AbantoDmaDirection::FromDevice as u8)
                        || e.desc.direction == (AbantoDmaDirection::Bidirectional as u8)
                };
                if inside && dir_ok {
                    return Ok(());
                }
                return Err(AbantoKernelError::CapabilityDenied);
            }
            i += 1;
        }
        Err(AbantoKernelError::CapabilityDenied)
    }
}

/// Maximum concurrent granted BAR MMIO regions tracked by the HAL table.
pub const MAX_MMIO_GRANTS: usize = 32;

/// Capability-gated MMIO BAR aperture granted to one isolated Ring-3 `.adm` driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MmioGrantEntry {
    /// Isolated domain holding exclusive access to this BAR aperture.
    pub owner: DomainId,
    /// Granule-aligned physical start address of the MMIO BAR.
    pub base_phys: u64,
    /// Granule-aligned byte size of the granted MMIO region.
    pub byte_len: u64,
    /// Capability token authorizing MMIO BAR access.
    pub cap_token: AbantoCapToken,
    /// True while this MMIO grant slot is active.
    pub active: bool,
}

impl MmioGrantEntry {
    const fn empty() -> Self {
        Self {
            owner: DomainId::KERNEL,
            base_phys: 0,
            byte_len: 0,
            cap_token: AbantoCapToken::EMPTY,
            active: false,
        }
    }
}

/// Static zero-heap BAR MMIO grant table enforcing non-overlapping domain ownership.
#[derive(Clone, Copy, Debug)]
pub struct MmioGrantTable {
    entries: [MmioGrantEntry; MAX_MMIO_GRANTS],
    granule: PageGranule,
}

impl MmioGrantTable {
    /// Creates an empty BAR MMIO grant table.
    pub const fn new(granule: PageGranule) -> Self {
        Self {
            entries: [MmioGrantEntry::empty(); MAX_MMIO_GRANTS],
            granule,
        }
    }

    /// Grants exclusive MMIO access over `[base_phys, base_phys + byte_len)` to `owner`.
    pub fn grant_mmio_bar(
        &mut self,
        owner: DomainId,
        base_phys: u64,
        byte_len: u64,
        cap_token: AbantoCapToken,
    ) -> Result<usize, AbantoKernelError> {
        if byte_len == 0 || cap_token == AbantoCapToken::EMPTY {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let end = base_phys
            .checked_add(byte_len)
            .ok_or(AbantoKernelError::InvalidArgument)?;
        if !self.granule.is_aligned(base_phys) || !self.granule.is_aligned(byte_len) {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        let mut free_idx = None;
        let mut i = 0usize;
        while i < MAX_MMIO_GRANTS {
            let e = self.entries[i];
            if e.active {
                let e_end = e.base_phys.saturating_add(e.byte_len);
                if base_phys < e_end && e.base_phys < end {
                    return Err(AbantoKernelError::Busy);
                }
            } else if free_idx.is_none() {
                free_idx = Some(i);
            }
            i += 1;
        }
        let idx = free_idx.ok_or(AbantoKernelError::OutOfMemory)?;
        self.entries[idx] = MmioGrantEntry {
            owner,
            base_phys,
            byte_len,
            cap_token,
            active: true,
        };
        Ok(idx)
    }

    /// Verifies that `caller` holding `cap_token` may access `[phys_addr, phys_addr + byte_len)`.
    pub fn check_mmio_access(
        &self,
        caller: DomainId,
        cap_token: AbantoCapToken,
        phys_addr: u64,
        byte_len: u64,
    ) -> Result<(), AbantoKernelError> {
        if byte_len == 0 || cap_token == AbantoCapToken::EMPTY {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        let end = phys_addr
            .checked_add(byte_len)
            .ok_or(AbantoKernelError::InvalidArgument)?;
        let mut i = 0usize;
        while i < MAX_MMIO_GRANTS {
            let e = self.entries[i];
            if e.active && e.owner == caller && e.cap_token == cap_token {
                let e_end = e.base_phys.saturating_add(e.byte_len);
                if phys_addr >= e.base_phys && end <= e_end {
                    return Ok(());
                }
                return Err(AbantoKernelError::CapabilityDenied);
            }
            i += 1;
        }
        Err(AbantoKernelError::CapabilityDenied)
    }

    /// Revokes every MMIO BAR grant held by `domain` (e.g., on quarantine).
    pub fn reclaim_domain(&mut self, domain: DomainId) -> usize {
        let mut freed = 0usize;
        let mut i = 0usize;
        while i < MAX_MMIO_GRANTS {
            if self.entries[i].active && self.entries[i].owner == domain {
                self.entries[i].active = false;
                freed += 1;
            }
            i += 1;
        }
        freed
    }
}

/// Atomically revokes ALL DMA windows and BAR MMIO grants for a quarantined driver domain.
pub fn revoke_domain_all(
    dma: &mut DmaWindowTable,
    mmio: &mut MmioGrantTable,
    domain: DomainId,
) -> (usize, usize) {
    (dma.reclaim_domain(domain), mmio.reclaim_domain(domain))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_granule_alignment_overlap_and_reclaim() {
        let mut tbl = DmaWindowTable::new(PageGranule::K4);
        let desc = AbantoDmaBufferDesc {
            io_addr: 0x10_0000,
            byte_len: 0x4000,
            window_cap: AbantoCapToken(0x1_0000_0001),
            direction: AbantoDmaDirection::Bidirectional as u8,
            reserved: [0u8; 7],
        };
        let slot = tbl.register(DomainId(3), desc).expect("registered");
        assert_eq!(slot, 0);
        assert_eq!(tbl.register(DomainId(4), desc), Err(AbantoKernelError::Busy));

        let mut unaligned = desc;
        unaligned.io_addr = 0x20_0100;
        assert_eq!(
            tbl.register(DomainId(3), unaligned),
            Err(AbantoKernelError::GranuleMismatch)
        );
        assert_eq!(tbl.reclaim_domain(DomainId(3)), 1);
        assert!(tbl.register(DomainId(4), desc).is_ok());
    }

    #[test]
    fn enforces_dma_mmio_bounds_and_atomic_quarantine_revocation() {
        let mut dma = DmaWindowTable::new(PageGranule::K4);
        let mut mmio = MmioGrantTable::new(PageGranule::K4);
        let drv = DomainId(7);
        let dma_cap = AbantoCapToken(0x2_0000_0001);
        let mmio_cap = AbantoCapToken(0x3_0000_0001);

        let desc = AbantoDmaBufferDesc {
            io_addr: 0x40_0000,
            byte_len: 0x2000,
            window_cap: dma_cap,
            direction: AbantoDmaDirection::ToDevice as u8,
            reserved: [0u8; 7],
        };
        assert!(dma.register(drv, desc).is_ok());
        assert!(mmio.grant_mmio_bar(drv, 0xFEB0_0000, 0x4000, mmio_cap).is_ok());

        // Authorized access passes
        assert_eq!(dma.check_dma_access(drv, dma_cap, 0x40_0000, 4096, true), Ok(()));
        assert_eq!(mmio.check_mmio_access(drv, mmio_cap, 0xFEB0_1000, 4), Ok(()));

        // Out-of-bounds, wrong-direction, and cross-domain accesses denied
        assert_eq!(
            dma.check_dma_access(drv, dma_cap, 0x40_1000, 8192, true),
            Err(AbantoKernelError::CapabilityDenied)
        );
        assert_eq!(
            dma.check_dma_access(drv, dma_cap, 0x40_0000, 4096, false),
            Err(AbantoKernelError::CapabilityDenied)
        );
        assert_eq!(
            mmio.check_mmio_access(DomainId(8), mmio_cap, 0xFEB0_0000, 4),
            Err(AbantoKernelError::CapabilityDenied)
        );

        // Quarantine revokes both DMA & MMIO atomically
        assert_eq!(revoke_domain_all(&mut dma, &mut mmio, drv), (1, 1));
        assert_eq!(
            dma.check_dma_access(drv, dma_cap, 0x40_0000, 4096, true),
            Err(AbantoKernelError::CapabilityDenied)
        );
        assert_eq!(
            mmio.check_mmio_access(drv, mmio_cap, 0xFEB0_0000, 4),
            Err(AbantoKernelError::CapabilityDenied)
        );
    }
}
