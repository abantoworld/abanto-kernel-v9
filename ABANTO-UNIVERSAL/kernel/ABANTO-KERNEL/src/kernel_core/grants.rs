// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-kernel.akb` · AKB8 · Ring-0 Zero-Copy Grants & Doorbells)
// Environment: #![no_std], zero unsafe, zero alloc

//! Zero-Copy **Capability-Checked Page Grants (`FLAG_BORROWED`)** and **Fastpath Doorbells**.
//!
//! Pure Hybrid Kernel invariant:
//! - No bounce buffers or byte-copy loops ever traverse Ring-0 boundaries.
//! - Lending pages with `FLAG_BORROWED` records exclusive unmapping (`lender_unmapped = true`)
//!   on the lender while granting direct physical/MMU access to the borrower.
//! - Lock-free SPSC shared rings coordinate data movement across domains using lightweight
//!   1-word fastpath doorbells registered in [`FastpathDoorbellTable`].

use abanto_ipc_protocol::{
    AbantoCapToken, AbantoDoorbellId, AbantoEndpointId, AbantoSharedWindow,
    ABANTO_SHMEM_FLAG_READ, ABANTO_SHMEM_FLAG_TRANSFER, ABANTO_SHMEM_FLAG_WRITE, FLAG_BORROWED,
};
use abanto_kernel_abi::AbantoKernelError;

use crate::hal::PageGranule;
use crate::kernel_core::domain::DomainId;

/// Maximum concurrent capability-checked zero-copy page grants tracked in Ring-0.
pub const MAX_PAGE_GRANTS: usize = 64;

/// Maximum fastpath doorbells tracked for cross-domain lock-free SPSC ring wakes.
pub const MAX_DOORBELLS: usize = 32;

/// One capability-checked zero-copy page grant connecting a lender and borrower domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageGrantEntry {
    /// Capability token authorizing access to the granted physical pages.
    pub grant_cap: AbantoCapToken,
    /// Domain that lent the physical pages.
    pub lender: DomainId,
    /// Domain currently holding zero-copy access to the pages.
    pub borrower: DomainId,
    /// Granule-aligned physical start address of the lent range.
    pub phys_base: u64,
    /// Granule-aligned byte length of the lent range.
    pub byte_len: u64,
    /// Wire descriptor handed to the borrower (`FLAG_BORROWED` or `TRANSFER`).
    pub window: AbantoSharedWindow,
    /// True while lender's mapping is suspended (`FLAG_BORROWED` exclusive borrow).
    pub lender_unmapped: bool,
    /// True when this slot represents an active zero-copy page grant.
    pub active: bool,
}

impl PageGrantEntry {
    const fn empty() -> Self {
        Self {
            grant_cap: AbantoCapToken::EMPTY,
            lender: DomainId::KERNEL,
            borrower: DomainId::KERNEL,
            phys_base: 0,
            byte_len: 0,
            window: AbantoSharedWindow {
                region_handle: 0,
                byte_len: 0,
                offset: 0,
                access_flags: 0,
                reserved: 0,
            },
            lender_unmapped: false,
            active: false,
        }
    }
}

/// Static zero-heap Ring-0 table tracking zero-copy `FLAG_BORROWED` page grants.
#[derive(Clone, Copy, Debug)]
pub struct PageGrantTable {
    entries: [PageGrantEntry; MAX_PAGE_GRANTS],
    granule: PageGranule,
    next_cap_id: u64,
}

impl PageGrantTable {
    /// Creates an empty zero-copy page grant table aligned to `granule`.
    pub const fn new(granule: PageGranule) -> Self {
        Self {
            entries: [PageGrantEntry::empty(); MAX_PAGE_GRANTS],
            granule,
            next_cap_id: 0x4752_0000_0001,
        }
    }

    /// Creates an exclusive zero-copy [`FLAG_BORROWED`] page grant from `lender` to `borrower`.
    ///
    /// Guarantees:
    /// - Zero `memcpy` / zero bounce buffers (`phys_base` is shared/rebound directly).
    /// - Prevents physical range overlap across active grants (zero unsafe aliasing).
    /// - Suspends lender ownership (`lender_unmapped = true`) until [`Self::return_borrowed_pages`]
    ///   or domain teardown restores it.
    pub fn grant_borrowed_pages(
        &mut self,
        lender: DomainId,
        borrower: DomainId,
        phys_base: u64,
        byte_len: u64,
        rw_flags: u32,
    ) -> Result<PageGrantEntry, AbantoKernelError> {
        if lender == borrower || phys_base == 0 || byte_len == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if (rw_flags & !(ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE)) != 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if (rw_flags & ABANTO_SHMEM_FLAG_TRANSFER) != 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let granule_bytes = self
            .granule
            .byte_size()
            .ok_or(AbantoKernelError::UnsupportedArch)?;
        if !self.granule.is_aligned(phys_base) || !self.granule.is_aligned(byte_len) {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        let end = phys_base
            .checked_add(byte_len)
            .ok_or(AbantoKernelError::InvalidArgument)?;

        let mut free_idx = None;
        let mut i = 0usize;
        while i < MAX_PAGE_GRANTS {
            let e = self.entries[i];
            if e.active {
                let e_end = e.phys_base.saturating_add(e.byte_len);
                if phys_base < e_end && e.phys_base < end {
                    return Err(AbantoKernelError::Busy);
                }
            } else if free_idx.is_none() {
                free_idx = Some(i);
            }
            i += 1;
        }

        let idx = free_idx.ok_or(AbantoKernelError::OutOfMemory)?;
        let cap_raw = self.next_cap_id;
        self.next_cap_id = self.next_cap_id.wrapping_add(1).max(1);
        let grant_cap = AbantoCapToken(cap_raw);

        let access_flags = rw_flags | ABANTO_SHMEM_FLAG_READ | FLAG_BORROWED;
        let window = AbantoSharedWindow {
            region_handle: cap_raw,
            byte_len,
            offset: 0,
            access_flags,
            reserved: 0,
        };
        window
            .validate_for_granule(granule_bytes)
            .map_err(|_| AbantoKernelError::InvalidArgument)?;

        let entry = PageGrantEntry {
            grant_cap,
            lender,
            borrower,
            phys_base,
            byte_len,
            window,
            lender_unmapped: true,
            active: true,
        };
        self.entries[idx] = entry;
        Ok(entry)
    }

    /// Verifies zero-copy borrowed access for `caller` holding `grant_cap`.
    pub fn check_borrowed_access(
        &self,
        caller: DomainId,
        grant_cap: AbantoCapToken,
        offset: u64,
        byte_len: u64,
        require_write: bool,
    ) -> Result<u64, AbantoKernelError> {
        if grant_cap == AbantoCapToken::EMPTY || byte_len == 0 {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        let end = offset
            .checked_add(byte_len)
            .ok_or(AbantoKernelError::InvalidArgument)?;
        let mut i = 0usize;
        while i < MAX_PAGE_GRANTS {
            let e = self.entries[i];
            if e.active && e.grant_cap == grant_cap {
                if e.borrower != caller || !e.lender_unmapped {
                    return Err(AbantoKernelError::CapabilityDenied);
                }
                if require_write && (e.window.access_flags & ABANTO_SHMEM_FLAG_WRITE) == 0 {
                    return Err(AbantoKernelError::CapabilityDenied);
                }
                if end > e.byte_len {
                    return Err(AbantoKernelError::CapabilityDenied);
                }
                return Ok(e.phys_base.saturating_add(offset));
            }
            i += 1;
        }
        Err(AbantoKernelError::NotFound)
    }

    /// Atomically returns a [`FLAG_BORROWED`] page grant back to its original lender with zero copies.
    pub fn return_borrowed_pages(
        &mut self,
        caller: DomainId,
        grant_cap: AbantoCapToken,
    ) -> Result<DomainId, AbantoKernelError> {
        if grant_cap == AbantoCapToken::EMPTY {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let mut i = 0usize;
        while i < MAX_PAGE_GRANTS {
            let e = self.entries[i];
            if e.active && e.grant_cap == grant_cap {
                if caller != e.borrower && caller != DomainId::KERNEL {
                    return Err(AbantoKernelError::CapabilityDenied);
                }
                let lender = e.lender;
                self.entries[i].active = false;
                self.entries[i].lender_unmapped = false;
                return Ok(lender);
            }
            i += 1;
        }
        Err(AbantoKernelError::NotFound)
    }

    /// Reclaims all active page grants involving `domain` (e.g., on domain crash or quarantine).
    pub fn reclaim_domain(&mut self, domain: DomainId) -> usize {
        let mut freed = 0usize;
        let mut i = 0usize;
        while i < MAX_PAGE_GRANTS {
            let e = self.entries[i];
            if e.active && (e.lender == domain || e.borrower == domain) {
                self.entries[i].active = false;
                self.entries[i].lender_unmapped = false;
                freed += 1;
            }
            i += 1;
        }
        freed
    }

    /// Returns the number of currently active zero-copy page grants.
    pub fn active_count(&self) -> usize {
        let mut count = 0usize;
        let mut i = 0usize;
        while i < MAX_PAGE_GRANTS {
            if self.entries[i].active {
                count += 1;
            }
            i += 1;
        }
        count
    }
}

/// Fastpath doorbell slot notifying a receiver of new SPSC ring descriptors without copying bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoorbellSlot {
    /// Doorbell identifier returned to the owning domain.
    pub id: AbantoDoorbellId,
    /// Domain permitted to poll/consume notifications on this doorbell.
    pub owner: DomainId,
    /// Associated IPC endpoint identifier.
    pub target_endpoint: AbantoEndpointId,
    /// Monotonic kick counter.
    pub kicks: u64,
    /// Active slot marker.
    pub active: bool,
}

impl DoorbellSlot {
    const fn empty() -> Self {
        Self {
            id: AbantoDoorbellId::NONE,
            owner: DomainId::KERNEL,
            target_endpoint: AbantoEndpointId::NONE,
            kicks: 0,
            active: false,
        }
    }
}

/// Static zero-heap fastpath doorbell registry for lock-free SPSC shared rings.
#[derive(Clone, Copy, Debug)]
pub struct FastpathDoorbellTable {
    slots: [DoorbellSlot; MAX_DOORBELLS],
    next_id: u64,
}

impl Default for FastpathDoorbellTable {
    fn default() -> Self {
        Self::new()
    }
}

impl FastpathDoorbellTable {
    /// Creates an empty Ring-0 fastpath doorbell registry.
    pub const fn new() -> Self {
        Self {
            slots: [DoorbellSlot::empty(); MAX_DOORBELLS],
            next_id: 1,
        }
    }

    /// Registers a fastpath doorbell owned by `owner` and bound to `target_endpoint`.
    pub fn register_doorbell(
        &mut self,
        owner: DomainId,
        target_endpoint: AbantoEndpointId,
    ) -> Result<AbantoDoorbellId, AbantoKernelError> {
        if !target_endpoint.is_valid() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let mut i = 0usize;
        while i < MAX_DOORBELLS {
            if !self.slots[i].active {
                let id = AbantoDoorbellId(self.next_id);
                self.next_id = self.next_id.wrapping_add(1).max(1);
                self.slots[i] = DoorbellSlot {
                    id,
                    owner,
                    target_endpoint,
                    kicks: 0,
                    active: true,
                };
                return Ok(id);
            }
            i += 1;
        }
        Err(AbantoKernelError::OutOfMemory)
    }

    /// Rings a registered fastpath doorbell with zero payload copying.
    pub fn ring_doorbell(&mut self, id: AbantoDoorbellId) -> Result<u64, AbantoKernelError> {
        if !id.is_valid() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let mut i = 0usize;
        while i < MAX_DOORBELLS {
            if self.slots[i].active && self.slots[i].id == id {
                self.slots[i].kicks = self.slots[i].kicks.saturating_add(1);
                return Ok(self.slots[i].kicks);
            }
            i += 1;
        }
        Err(AbantoKernelError::NotFound)
    }

    /// Reads the current monotonic kick count of an owned doorbell.
    pub fn kicks_for(&self, id: AbantoDoorbellId) -> Result<u64, AbantoKernelError> {
        if !id.is_valid() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let mut i = 0usize;
        while i < MAX_DOORBELLS {
            if self.slots[i].active && self.slots[i].id == id {
                return Ok(self.slots[i].kicks);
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
    fn enforces_exclusive_flag_borrowed_grant_and_zero_copy_return() {
        let mut grants = PageGrantTable::new(PageGranule::K4);
        let app = DomainId(4);
        let gui = DomainId(3);

        let entry = grants
            .grant_borrowed_pages(app, gui, 0x0080_0000, 8192, ABANTO_SHMEM_FLAG_WRITE)
            .expect("grant created");
        assert!(entry.lender_unmapped);
        assert!(entry.window.is_borrowed());
        assert_eq!(grants.active_count(), 1);

        // Lender cannot access while pages are exclusively lent; borrower can.
        assert_eq!(
            grants.check_borrowed_access(app, entry.grant_cap, 0, 4096, true),
            Err(AbantoKernelError::CapabilityDenied)
        );
        assert_eq!(
            grants.check_borrowed_access(gui, entry.grant_cap, 4096, 4096, true),
            Ok(0x0080_1000)
        );

        // Aliasing physical pages across another grant is blocked.
        assert_eq!(
            grants.grant_borrowed_pages(app, gui, 0x0080_1000, 4096, ABANTO_SHMEM_FLAG_READ),
            Err(AbantoKernelError::Busy)
        );

        // Return transfers pages back cleanly to lender with zero copy.
        assert_eq!(grants.return_borrowed_pages(gui, entry.grant_cap), Ok(app));
        assert_eq!(grants.active_count(), 0);
    }

    #[test]
    fn fastpath_doorbell_signals_spsc_rings_without_copy() {
        let mut bells = FastpathDoorbellTable::new();
        let db = bells
            .register_doorbell(DomainId(2), AbantoEndpointId(9))
            .expect("doorbell");
        assert_eq!(bells.ring_doorbell(db), Ok(1));
        assert_eq!(bells.ring_doorbell(db), Ok(2));
        assert_eq!(bells.kicks_for(db), Ok(2));
    }
}
