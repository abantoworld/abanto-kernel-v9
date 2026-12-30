// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abanto-nvme.adm` · ADM8 · Ring-3 Isolated Storage Driver)
// Environment: #![no_std], zero unsafe, zero alloc

//! Isolated Ring-3 **`abanto-nvme.adm`** PCIe BAR0 NVMe driver model.
//!
//! Manages bounded Admin and I/O Submission/Completion rings (64-byte SQE / 16-byte CQE)
//! over capability-checked 4Kn (`4096`-byte) DMA buffers without entering Ring-0.

use core::mem::{align_of, size_of};

/// NVMe BAR0 controller capabilities register offset.
pub const NVME_REG_CAP: u64 = 0x0000;
/// NVMe BAR0 specification version register offset.
pub const NVME_REG_VS: u64 = 0x0008;
/// NVMe BAR0 interrupt mask set register offset.
pub const NVME_REG_INTMS: u64 = 0x000C;
/// NVMe BAR0 controller configuration register offset.
pub const NVME_REG_CC: u64 = 0x0014;
/// NVMe BAR0 controller status register offset.
pub const NVME_REG_CSTS: u64 = 0x001C;
/// NVMe BAR0 admin queue attributes register offset.
pub const NVME_REG_AQA: u64 = 0x0024;
/// NVMe BAR0 admin submission queue base register offset.
pub const NVME_REG_ASQ: u64 = 0x0028;
/// NVMe BAR0 admin completion queue base register offset.
pub const NVME_REG_ACQ: u64 = 0x0030;
/// NVMe BAR0 Submission Queue 0 tail doorbell register offset.
pub const NVME_REG_SQ0_TDBL: u64 = 0x1000;
/// NVMe BAR0 Completion Queue 0 head doorbell register offset.
pub const NVME_REG_CQ0_HDBL: u64 = 0x1004;

/// Canonical 4Kn logical block size in bytes.
pub const NVME_BLOCK_BYTES_4KN: u64 = 4096;

/// Bounded depth of each static NVMe submission/completion queue pair.
pub const NVME_QUEUE_DEPTH: usize = 32;

/// NVMe command opcodes (Admin + NVM I/O).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NvmeOpcode {
    /// NVM write command opcode (`0x01`).
    IoWrite = 0x01,
    /// NVM read command opcode (`0x02`).
    IoRead = 0x02,
    /// Admin Create I/O Completion Queue opcode (`0x05`).
    CreateIoCq = 0x05,
    /// Tagged Admin Create I/O Submission Queue opcode (`0x81`).
    CreateIoSq = 0x01 | 0x80,
    /// Admin Identify controller/namespace opcode (`0x06`).
    Identify = 0x06,
}

/// 64-byte NVMe Submission Queue Entry (`SQE`).
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NvmeSqEntry {
    /// Command opcode byte.
    pub opcode: u8,
    /// Command flags (PSD / FUSE bits).
    pub flags: u8,
    /// Submission queue command identifier echoed in CQE.
    pub command_id: u16,
    /// Target NVMe namespace identifier.
    pub nsid: u32,
    /// Reserved command dwords `CDW2..=CDW3`.
    pub reserved: [u32; 2],
    /// Metadata DMA pointer (`MPTR`).
    pub mptr: u64,
    /// First Physical Region Page DMA address (`PRP1`).
    pub prp1: u64,
    /// Second Physical Region Page or PRP list pointer (`PRP2`).
    pub prp2: u64,
    /// Command-specific dword 10 (lower LBA bits for read/write).
    pub cdw10: u32,
    /// Command-specific dword 11 (upper LBA bits for read/write).
    pub cdw11: u32,
    /// Command-specific dword 12 (0-based logical block count).
    pub cdw12: u32,
    /// Command-specific dword 13.
    pub cdw13: u32,
    /// Command-specific dword 14.
    pub cdw14: u32,
    /// Command-specific dword 15.
    pub cdw15: u32,
}

impl NvmeSqEntry {
    /// Returns a zero-initialized empty NVMe submission entry.
    pub const fn empty() -> Self {
        Self {
            opcode: 0,
            flags: 0,
            command_id: 0,
            nsid: 0,
            reserved: [0; 2],
            mptr: 0,
            prp1: 0,
            prp2: 0,
            cdw10: 0,
            cdw11: 0,
            cdw12: 0,
            cdw13: 0,
            cdw14: 0,
            cdw15: 0,
        }
    }
}

/// 16-byte NVMe Completion Queue Entry (`CQE`).
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NvmeCqEntry {
    /// Command-specific completion dword 0.
    pub dw0: u32,
    /// Reserved completion dword 1.
    pub reserved: u32,
    /// Updated submission queue head pointer.
    pub sq_head: u16,
    /// Submission queue identifier that executed the command.
    pub sq_id: u16,
    /// Identifier of the completed submission entry.
    pub command_id: u16,
    /// Bits `1..=15` carry status code; bit `0` carries phase tag (`P`).
    pub status_phase: u16,
}

impl NvmeCqEntry {
    /// Returns a zero-initialized empty NVMe completion entry.
    pub const fn empty() -> Self {
        Self {
            dw0: 0,
            reserved: 0,
            sq_head: 0,
            sq_id: 0,
            command_id: 0,
            status_phase: 0,
        }
    }

    /// Returns the NVMe completion phase bit (`P`).
    #[inline]
    pub const fn phase(self) -> bool {
        (self.status_phase & 1) != 0
    }

    /// Returns the 15-bit NVMe completion status field (`0` indicates success).
    #[inline]
    pub const fn status_code(self) -> u16 {
        self.status_phase >> 1
    }
}

// Compile-time hardware wire layout locks.
const _: [(); 64] = [(); size_of::<NvmeSqEntry>()];
const _: [(); 8] = [(); align_of::<NvmeSqEntry>()];
const _: [(); 16] = [(); size_of::<NvmeCqEntry>()];
const _: [(); 8] = [(); align_of::<NvmeCqEntry>()];

/// Errors emitted by the `abanto-nvme.adm` queue driver.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NvmeAdmError {
    /// Submission queue reached its bounded capacity.
    QueueFull = 1,
    /// Supplied DMA address failed 4Kn alignment or bounds checks.
    InvalidDmaBuffer = 2,
    /// I/O transfer block count cannot be zero.
    ZeroBlockCount = 3,
}

/// Zero-heap NVMe Admin/I/O submission and completion queue pair.
#[derive(Clone, Copy, Debug)]
pub struct NvmeQueuePair {
    sq: [NvmeSqEntry; NVME_QUEUE_DEPTH],
    cq: [NvmeCqEntry; NVME_QUEUE_DEPTH],
    sq_tail: usize,
    cq_head: usize,
    cq_phase: bool,
    next_cid: u16,
    dma_base: u64,
    dma_len: u64,
    /// Physical base address of the granted NVMe BAR0 MMIO aperture.
    pub bar0_base: u64,
    /// Cumulative NVMe commands submitted through this queue pair.
    pub submitted_count: u64,
}

impl NvmeQueuePair {
    /// Initializes an isolated NVMe queue pair bound to one granted BAR0 + DMA arena.
    pub const fn new(bar0_base: u64, dma_base: u64, dma_len: u64) -> Self {
        Self {
            sq: [NvmeSqEntry::empty(); NVME_QUEUE_DEPTH],
            cq: [NvmeCqEntry::empty(); NVME_QUEUE_DEPTH],
            sq_tail: 0,
            cq_head: 0,
            cq_phase: true,
            next_cid: 1,
            dma_base,
            dma_len,
            bar0_base,
            submitted_count: 0,
        }
    }

    fn dma_range_ok(&self, prp1: u64, bytes: u64) -> bool {
        if bytes == 0 || (prp1 & (NVME_BLOCK_BYTES_4KN - 1)) != 0 {
            return false;
        }
        let end = match prp1.checked_add(bytes) {
            Some(v) => v,
            None => return false,
        };
        let arena_end = self.dma_base.saturating_add(self.dma_len);
        prp1 >= self.dma_base && end <= arena_end
    }

    /// Submits a bounded 4Kn NVMe read or write command into the SQ ring.
    pub fn submit_io_4kn(
        &mut self,
        is_write: bool,
        nsid: u32,
        lba: u64,
        block_count: u16,
        prp1: u64,
    ) -> Result<(u16, u64), NvmeAdmError> {
        if block_count == 0 {
            return Err(NvmeAdmError::ZeroBlockCount);
        }
        let total_bytes = (block_count as u64) * NVME_BLOCK_BYTES_4KN;
        if !self.dma_range_ok(prp1, total_bytes) {
            return Err(NvmeAdmError::InvalidDmaBuffer);
        }
        let cid = self.next_cid;
        self.next_cid = self.next_cid.wrapping_add(1).max(1);

        let entry = NvmeSqEntry {
            opcode: if is_write {
                NvmeOpcode::IoWrite as u8
            } else {
                NvmeOpcode::IoRead as u8
            },
            flags: 0,
            command_id: cid,
            nsid,
            reserved: [0; 2],
            mptr: 0,
            prp1,
            prp2: 0,
            cdw10: lba as u32,
            cdw11: (lba >> 32) as u32,
            cdw12: (block_count - 1) as u32,
            cdw13: 0,
            cdw14: 0,
            cdw15: 0,
        };
        self.sq[self.sq_tail] = entry;
        self.sq_tail = (self.sq_tail + 1) % NVME_QUEUE_DEPTH;
        self.submitted_count = self.submitted_count.saturating_add(1);
        Ok((cid, self.bar0_base + NVME_REG_SQ0_TDBL))
    }

    /// Posts a simulated/hardware completion entry into the CQ ring (used for unit verification).
    pub fn push_completion(&mut self, command_id: u16, status_code: u16) {
        let phase_bit = if self.cq_phase { 1u16 } else { 0u16 };
        self.cq[self.cq_head] = NvmeCqEntry {
            dw0: 0,
            reserved: 0,
            sq_head: self.sq_tail as u16,
            sq_id: 1,
            command_id,
            status_phase: (status_code << 1) | phase_bit,
        };
    }

    /// Polls the next matching completion entry according to the NVMe phase tag.
    pub fn poll_completion(&mut self) -> Option<NvmeCqEntry> {
        let cqe = self.cq[self.cq_head];
        if cqe.phase() != self.cq_phase {
            return None;
        }
        self.cq_head += 1;
        if self.cq_head == NVME_QUEUE_DEPTH {
            self.cq_head = 0;
            self.cq_phase = !self.cq_phase;
        }
        Some(cqe)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submits_4kn_dma_checked_io_and_polls_phase_tagged_completion() {
        let mut q = NvmeQueuePair::new(0xFEB0_0000, 0x0100_0000, 0x1_0000);
        assert_eq!(
            q.submit_io_4kn(true, 1, 64, 2, 0x0200_0000),
            Err(NvmeAdmError::InvalidDmaBuffer)
        );
        let (cid, doorbell) = q.submit_io_4kn(true, 1, 64, 2, 0x0100_1000).expect("submit ok");
        assert_eq!(doorbell, 0xFEB0_1000);
        q.push_completion(cid, 0);
        let cqe = q.poll_completion().expect("completion ready");
        assert_eq!(cqe.command_id, cid);
        assert_eq!(cqe.status_code(), 0);
    }
}
