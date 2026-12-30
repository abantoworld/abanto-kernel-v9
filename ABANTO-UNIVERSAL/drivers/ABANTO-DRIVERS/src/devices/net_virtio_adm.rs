// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-net.adm` · ADM8 · Ring-3 Isolated Network Driver)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-net.adm`** VirtIO-Net / Ethernet / Wi-Fi frame ring driver.
//!
//! Manages bounded zero-heap TX/RX DMA descriptors inside **`AsutraNetRing`**.

use core::mem::size_of;

use abanto_ipc_protocol::LockFreeSpscIndex;

/// Standard Ethernet MTU including header bytes.
pub const NET_FRAME_MAX_BYTES: usize = 1514;

/// Bounded depth of TX/RX descriptor rings inside `AsutraNetRing`.
pub const ASUTRA_NET_RING_CAP: usize = 32;

/// 12-byte VirtIO-Net modern header (`virtio_net_hdr_v1` layout).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VirtioNetHdr {
    /// Offload checksum/data validity flags.
    pub flags: u8,
    /// Generic segmentation offload protocol type.
    pub gso_type: u8,
    /// Ethernet/IP/transport header length in bytes.
    pub hdr_len: u16,
    /// Maximum GSO segment payload size in bytes.
    pub gso_size: u16,
    /// Checksum calculation start offset inside packet.
    pub csum_start: u16,
    /// Offset from `csum_start` where checksum is stored.
    pub csum_offset: u16,
    /// Number of merged RX descriptor buffers.
    pub num_buffers: u16,
}

const _: [(); 12] = [(); size_of::<VirtioNetHdr>()];

/// Bounded DMA frame descriptor placed inside TX/RX rings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetDmaFrameDesc {
    /// Physical or IOMMU DMA buffer base address.
    pub dma_addr: u64,
    /// Packet payload length in bytes (`1..=NET_FRAME_MAX_BYTES`).
    pub byte_len: u16,
    /// `true` when packet targets a Wi-Fi / 802.11 interface.
    pub is_wifi: bool,
    /// IEEE 802.1Q VLAN tag identifier (`0` if untagged).
    pub vlan_id: u16,
}

impl NetDmaFrameDesc {
    /// Returns a zero-initialized empty network DMA descriptor.
    pub const fn empty() -> Self {
        Self {
            dma_addr: 0,
            byte_len: 0,
            is_wifi: false,
            vlan_id: 0,
        }
    }
}

/// Zero-heap lock-free SPSC shared **`AsutraNetRing`** (TX + RX zero-copy DMA descriptor rings).
#[derive(Debug)]
pub struct AsutraNetRing {
    tx: [NetDmaFrameDesc; ASUTRA_NET_RING_CAP],
    rx: [NetDmaFrameDesc; ASUTRA_NET_RING_CAP],
    tx_spsc: LockFreeSpscIndex,
    rx_spsc: LockFreeSpscIndex,
    dma_base: u64,
    dma_len: u64,
}

impl AsutraNetRing {
    /// Creates an isolated lock-free SPSC TX/RX descriptor ring bounded to `[dma_base, dma_base + dma_len)`.
    pub const fn new(dma_base: u64, dma_len: u64) -> Self {
        Self {
            tx: [NetDmaFrameDesc::empty(); ASUTRA_NET_RING_CAP],
            rx: [NetDmaFrameDesc::empty(); ASUTRA_NET_RING_CAP],
            tx_spsc: LockFreeSpscIndex::new(ASUTRA_NET_RING_CAP),
            rx_spsc: LockFreeSpscIndex::new(ASUTRA_NET_RING_CAP),
            dma_base,
            dma_len,
        }
    }

    fn desc_in_bounds(&self, desc: &NetDmaFrameDesc) -> bool {
        if desc.byte_len == 0 || (desc.byte_len as usize) > NET_FRAME_MAX_BYTES {
            return false;
        }
        let end = match desc.dma_addr.checked_add(desc.byte_len as u64) {
            Some(v) => v,
            None => return false,
        };
        let arena_end = self.dma_base.saturating_add(self.dma_len);
        desc.dma_addr >= self.dma_base && end <= arena_end
    }

    /// Enqueues a DMA-bounds-checked TX Ethernet/Wi-Fi frame descriptor via lock-free SPSC.
    pub fn enqueue_tx(&mut self, desc: NetDmaFrameDesc) -> bool {
        if !self.desc_in_bounds(&desc) {
            return false;
        }
        let Some((slot_idx, next_tail)) = self.tx_spsc.try_acquire_write_slot() else {
            return false;
        };
        self.tx[slot_idx] = desc;
        let _ = self.tx_spsc.commit_write(next_tail);
        true
    }

    /// Dequeues the next pending TX descriptor via lock-free SPSC.
    pub fn dequeue_tx(&mut self) -> Option<NetDmaFrameDesc> {
        let Some((slot_idx, next_head)) = self.tx_spsc.try_acquire_read_slot() else {
            return None;
        };
        let d = self.tx[slot_idx];
        self.tx_spsc.commit_read(next_head);
        Some(d)
    }

    /// Posts a DMA-bounds-checked RX buffer descriptor for hardware receive via lock-free SPSC.
    pub fn enqueue_rx(&mut self, desc: NetDmaFrameDesc) -> bool {
        if !self.desc_in_bounds(&desc) {
            return false;
        }
        let Some((slot_idx, next_tail)) = self.rx_spsc.try_acquire_write_slot() else {
            return false;
        };
        self.rx[slot_idx] = desc;
        let _ = self.rx_spsc.commit_write(next_tail);
        true
    }

    /// Dequeues one completed RX descriptor via lock-free SPSC.
    pub fn dequeue_rx(&mut self) -> Option<NetDmaFrameDesc> {
        let Some((slot_idx, next_head)) = self.rx_spsc.try_acquire_read_slot() else {
            return None;
        };
        let d = self.rx[slot_idx];
        self.rx_spsc.commit_read(next_head);
        Some(d)
    }

    /// Returns cumulative lock-free TX + RX doorbell kicks.
    #[inline]
    pub fn doorbell_kicks(&self) -> u64 {
        self.tx_spsc
            .doorbell_kicks()
            .saturating_add(self.rx_spsc.doorbell_kicks())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_dma_bounds_on_asutra_net_tx_rx_rings() {
        let mut ring = AsutraNetRing::new(0x0200_0000, 0x1_0000);
        let ok_frame = NetDmaFrameDesc {
            dma_addr: 0x0200_0000,
            byte_len: 128,
            is_wifi: false,
            vlan_id: 0,
        };
        let oob_frame = NetDmaFrameDesc {
            dma_addr: 0x0300_0000,
            byte_len: 128,
            is_wifi: true,
            vlan_id: 0,
        };
        assert!(!ring.enqueue_tx(oob_frame));
        assert!(ring.enqueue_tx(ok_frame));
        assert_eq!(ring.dequeue_tx(), Some(ok_frame));
        assert!(ring.enqueue_rx(ok_frame));
        assert_eq!(ring.dequeue_rx(), Some(ok_frame));
    }
}
