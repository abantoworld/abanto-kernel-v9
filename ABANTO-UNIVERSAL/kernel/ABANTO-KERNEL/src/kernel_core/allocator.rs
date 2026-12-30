// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (Wave 1 Kernel Core — no_std Allocation Policy)
// Environment: #![no_std], zero unsafe, zero alloc

//! Explicit Ring-0 Zero-Heap allocation policy and deterministic `#![no_std]` frame cursor.
//!
//! Policy (`abanto-kernel.akb`):
//! - The entire Kernel Core compiles strictly with `#![no_std]` and `core` only.
//! - **Zero Heap Mandate:** Kernel dynamic heap allocation is permanently forbidden
//!   (`ALLOC_ENABLED == false`, `KERNEL_HEAP_FORBIDDEN == true`). Kernel tables use
//!   bounded boot-carved static pools and arenas frozen before Ring-3 execution.
//! - Dynamic heaps (`vec`, buffers, scene graphs) execute exclusively in Ring-3
//!   (`abanto-os.aos`, `asutra-gui.aui`, drivers, apps) over PMM-granted frames.

use abanto_kernel_abi::{AbantoMemoryKind, AbantoMemoryRegion};

use crate::hal::PageGranule;

/// Compile-time policy flag confirming `alloc` is disabled in `abanto-kernel.akb`.
pub const ALLOC_ENABLED: bool = false;

/// Compile-time policy flag confirming dynamic kernel heaps are permanently forbidden in Ring-0.
pub const KERNEL_HEAP_FORBIDDEN: bool = true;

/// Lifecycle state of the Ring-0 static frame reservation subsystem.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocatorState {
    /// No backing memory has been initialized yet (`core`-only mode).
    Uninitialized = 0,
    /// Early boot monotonic physical frame cursor active for static arenas/page tables.
    BootBump = 1,
    /// Static control-block pools carved and bound to profile limits (Zero Heap).
    StaticArenaLocked = 2,
    /// Reservation permanently frozen after `CoreReady` or on panic/quiesce path.
    Frozen = 3,
}

/// Errors emitted by kernel allocation policy and frame cursor operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocError {
    /// Kernel allocator has not been initialized for this request.
    NotInitialized,
    /// Requested byte length or frame count was zero.
    ZeroSize,
    /// Requested alignment was zero or not a power of two.
    InvalidAlignment,
    /// Provided physical region is not [`AbantoMemoryKind::Usable`] or overflows `u64`.
    InvalidBackingRegion,
    /// Insufficient remaining capacity to satisfy the allocation request.
    OutOfMemory,
    /// Allocation request attempted while allocator is frozen.
    Frozen,
}

/// Architecture-neutral contract implemented by Ring-0 static frame cursors
/// and bounded boot-time arena allocators (without ever enabling a kernel heap).
pub trait KernelAllocatorContract {
    /// Returns the current lifecycle state of this allocator.
    fn state(&self) -> AllocatorState;

    /// Total backing capacity tracked by this allocator (bytes).
    fn capacity_bytes(&self) -> u64;

    /// Bytes currently reserved/allocated from this allocator.
    fn allocated_bytes(&self) -> u64;

    /// Reserves a contiguous region of `byte_len` bytes aligned to `align`.
    fn alloc_aligned(&mut self, byte_len: u64, align: u64) -> Result<u64, AllocError>;

    /// Releases a previously allocated region (bump cursors return `Err` or no-op by policy).
    fn release(&mut self, addr: u64, byte_len: u64) -> Result<(), AllocError>;
}

/// Deterministic, zero-`unsafe`, overflow-safe early-boot physical frame cursor.
///
/// Allocates strictly upward inside a single validated `AbantoMemoryKind::Usable`
/// region aligned to the configured [`PageGranule`]. Intended for early page
/// table and boot metadata reservation before any heap exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BumpFrameCursor {
    state: AllocatorState,
    base: u64,
    end: u64,
    next: u64,
    granule: PageGranule,
}

impl BumpFrameCursor {
    /// Creates a new bump cursor backed by a single `Usable` memory region.
    pub const fn from_usable_region(
        region: AbantoMemoryRegion,
        granule: PageGranule,
    ) -> Result<Self, AllocError> {
        if region.kind != (AbantoMemoryKind::Usable as u32) || region.byte_len == 0 {
            return Err(AllocError::InvalidBackingRegion);
        }
        let end = match region.phys_start.checked_add(region.byte_len) {
            Some(v) => v,
            None => return Err(AllocError::InvalidBackingRegion),
        };
        if !granule.is_aligned(region.phys_start) || !granule.is_aligned(region.byte_len) {
            return Err(AllocError::InvalidAlignment);
        }
        Ok(Self {
            state: AllocatorState::BootBump,
            base: region.phys_start,
            end,
            next: region.phys_start,
            granule,
        })
    }

    /// Freezes further allocations (e.g., on transition to panic or handoff).
    pub fn freeze(&mut self) {
        self.state = AllocatorState::Frozen;
    }

    /// Returns the remaining unallocated byte capacity.
    #[inline]
    pub const fn remaining_bytes(&self) -> u64 {
        self.end.saturating_sub(self.next)
    }

    /// Reserves `frame_count` contiguous frames sized to the active [`PageGranule`].
    ///
    /// For [`PageGranule::NoMmu`], falls back to `4096`-byte logical units so
    /// callers receive explicit deterministic bounds.
    pub fn alloc_frames(&mut self, frame_count: u64) -> Result<u64, AllocError> {
        if frame_count == 0 {
            return Err(AllocError::ZeroSize);
        }
        let unit = self.granule.byte_size().unwrap_or(4096);
        let bytes = frame_count.checked_mul(unit).ok_or(AllocError::OutOfMemory)?;
        self.alloc_aligned(bytes, unit)
    }
}

impl KernelAllocatorContract for BumpFrameCursor {
    #[inline]
    fn state(&self) -> AllocatorState {
        self.state
    }

    #[inline]
    fn capacity_bytes(&self) -> u64 {
        self.end.saturating_sub(self.base)
    }

    #[inline]
    fn allocated_bytes(&self) -> u64 {
        self.next.saturating_sub(self.base)
    }

    fn alloc_aligned(&mut self, byte_len: u64, align: u64) -> Result<u64, AllocError> {
        if matches!(self.state, AllocatorState::Uninitialized) {
            return Err(AllocError::NotInitialized);
        }
        if matches!(self.state, AllocatorState::Frozen) {
            return Err(AllocError::Frozen);
        }
        if byte_len == 0 {
            return Err(AllocError::ZeroSize);
        }
        if align == 0 || !align.is_power_of_two() {
            return Err(AllocError::InvalidAlignment);
        }
        let mask = align - 1;
        let aligned_start = self
            .next
            .checked_add(mask)
            .ok_or(AllocError::OutOfMemory)?
            & !mask;
        let alloc_end = aligned_start
            .checked_add(byte_len)
            .ok_or(AllocError::OutOfMemory)?;
        if alloc_end > self.end {
            return Err(AllocError::OutOfMemory);
        }
        self.next = alloc_end;
        Ok(aligned_start)
    }

    fn release(&mut self, _addr: u64, _byte_len: u64) -> Result<(), AllocError> {
        // Early monotonic bump cursor does not reclaim individual allocations.
        Err(AllocError::NotInitialized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usable(phys_start: u64, byte_len: u64) -> AbantoMemoryRegion {
        AbantoMemoryRegion {
            phys_start,
            byte_len,
            kind: AbantoMemoryKind::Usable as u32,
            flags: 0,
        }
    }

    #[test]
    fn alloc_feature_policy_is_strictly_disabled() {
        const { assert!(!ALLOC_ENABLED); }
        const { assert!(KERNEL_HEAP_FORBIDDEN); }
    }

    #[test]
    fn bump_cursor_allocates_aligned_and_enforces_bounds() {
        let mut cursor =
            BumpFrameCursor::from_usable_region(usable(0x10_0000, 0x1_0000), PageGranule::K16)
                .expect("valid 64 KiB region at 16 KiB granule");
        assert_eq!(cursor.state(), AllocatorState::BootBump);
        assert_eq!(cursor.capacity_bytes(), 0x1_0000);

        let a = cursor.alloc_frames(1).expect("first 16K frame");
        assert_eq!(a, 0x10_0000);
        let b = cursor.alloc_frames(2).expect("next 32K");
        assert_eq!(b, 0x10_4000);
        assert_eq!(cursor.remaining_bytes(), 0x4000);
        assert_eq!(cursor.alloc_frames(2), Err(AllocError::OutOfMemory));
        assert_eq!(cursor.alloc_frames(0), Err(AllocError::ZeroSize));
        assert_eq!(
            cursor.alloc_aligned(16, 3),
            Err(AllocError::InvalidAlignment)
        );

        cursor.freeze();
        assert_eq!(cursor.alloc_frames(1), Err(AllocError::Frozen));
    }

    #[test]
    fn rejects_non_usable_or_misaligned_backing_regions() {
        let reserved = AbantoMemoryRegion {
            phys_start: 0x10_0000,
            byte_len: 0x4000,
            kind: AbantoMemoryKind::PlatformReserved as u32,
            flags: 0,
        };
        assert_eq!(
            BumpFrameCursor::from_usable_region(reserved, PageGranule::K4),
            Err(AllocError::InvalidBackingRegion)
        );
        assert_eq!(
            BumpFrameCursor::from_usable_region(usable(0x1000, 0x1000), PageGranule::K64),
            Err(AllocError::InvalidAlignment)
        );
    }
}
