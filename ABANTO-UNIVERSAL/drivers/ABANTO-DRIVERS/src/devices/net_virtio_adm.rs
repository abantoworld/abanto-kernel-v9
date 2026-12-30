// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-net.adm` · ADM8 · Ring-3 Isolated Network Driver)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-net.adm`** VirtIO-Net / Ethernet / Wi-Fi frame ring driver.
//!
//! Manages bounded zero-heap TX/RX DMA descriptors inside **`AsutraNetRing`**.

use core::mem::size_of;

/// Standard Ethernet MTU including header bytes.
pub const NET_FRAME_MAX_BYTES: usize = 1514;

/// Bounded depth of TX/RX descriptor rings inside `AsutraNetRing`.
pub const ASUTRA_NET_RING_CAP: usize = 32;

/// 12-byte VirtIO-Net modern header (`virtio_net_hdr_v1` layout).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VirtioNetHdr {
    pub flags: u8,
    pub gso_type: u8,
    pub hdr_len: u16,
    pub gso_size: u16,
    pub csum_start: u16,
    pub csum_offset: u16,
    pub num_buffers: u16,
}

const _: [(); 12] = [(); size_of::<VirtioNetHdr>()];

/// Bounded DMA frame descriptor placed inside TX/RX rings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetDmaFrameDesc {
    pub dma_addr: u64,
    pub byte_len: u16,
    pub is_wifi: bool,
    pub vlan_id: u16,
}

impl NetDmaFrameDesc {
    pub const fn empty() -> Self {
        Self {
            dma_addr: 0,
            byte_len: 0,
            is_wifi: false,
            vlan_id: 0,
        }
    }
}

/// Zero-heap bounded **`AsutraNetRing`** (TX + RX DMA descriptor rings).
#[derive(Clone, Copy, Debug)]
pub struct AsutraNetRing {
    tx: [NetDmaFrameDesc; ASUTRA_NET_RING_CAP],
    rx: [NetDmaFrameDesc; ASUTRA_NET_RING_CAP],
    tx_head: usize,
    tx_tail: usize,
    tx_count: usize,
    rx_head: usize,
    rx_tail: usize,
    rx_count: usize,
    dma_base: u64,
    dma_len: u64,
}

impl AsutraNetRing {
    pub const fn new(dma_base: u64, dma_len: u64) -> Self {
        Self {
            tx: [NetDmaFrameDesc::empty(); ASUTRA_NET_RING_CAP],
            rx: [NetDmaFrameDesc::empty(); ASUTRA_NET_RING_CAP],
            tx_head: 0,
            tx_tail: 0,
            tx_count: 0,
            rx_head: 0,
            rx_tail: 0,
            rx_count: 0,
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

    /// Enqueues a DMA-bounds-checked TX Ethernet/Wi-Fi frame descriptor.
    pub fn enqueue_tx(&mut self, desc: NetDmaFrameDesc) -> bool {
        if self.tx_count == ASUTRA_NET_RING_CAP || !self.desc_in_bounds(&desc) {
            return false;
        }
        self.tx[self.tx_tail] = desc;
        self.tx_tail = (self.tx_tail + 1) % ASUTRA_NET_RING_CAP;
        self.tx_count += 1;
        true
    }

    /// Dequeues the next pending TX descriptor.
    pub fn dequeue_tx(&mut self) -> Option<NetDmaFrameDesc> {
        if self.tx_count == 0 {
            return None;
        }
        let d = self.tx[self.tx_head];
        self.tx_head = (self.tx_head + 1) % ASUTRA_NET_RING_CAP;
        self.tx_count -= 1;
        Some(d)
    }

    /// Posts a DMA-bounds-checked RX buffer descriptor for hardware receive.
    pub fn enqueue_rx(&mut self, desc: NetDmaFrameDesc) -> bool {
        if self.rx_count == ASUTRA_NET_RING_CAP || !self.desc_in_bounds(&desc) {
            return false;
        }
        self.rx[self.rx_tail] = desc;
        self.rx_tail = (self.rx_tail + 1) % ASUTRA_NET_RING_CAP;
        self.rx_count += 1;
        true
    }

    /// Dequeues one completed RX descriptor.
    pub fn dequeue_rx(&mut self) -> Option<NetDmaFrameDesc> {
        if self.rx_count == 0 {
            return None;
        }
        let d = self.rx[self.rx_head];
        self.rx_head = (self.rx_head + 1) % ASUTRA_NET_RING_CAP;
        self.rx_count -= 1;
        Some(d)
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
