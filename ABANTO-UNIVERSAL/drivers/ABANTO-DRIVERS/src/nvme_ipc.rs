// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-drivers (`abantofs.adm` ↔ `abanto-nvme.adm` · ADM8 · Ring-3 IPC)
// Environment: #![no_std], zero unsafe, zero alloc

//! Zero-kernel-bloat IPC bridge connecting Ring-3 `abantofs.adm` / `abantofs_v25.adm`
//! (`AFS-ULTIMA`) directly to the isolated Ring-3 `abanto-nvme.adm` block driver.
//!
//! No filesystem or storage code enters `abanto-kernel.akb`; block transfers travel
//! solely via capability-checked [`AbantoIpcHeader`] envelopes and zero-copy
//! [`AbantoSharedWindow`] descriptors.

use abanto_ipc_protocol::{
    AbantoCapToken, AbantoEndpointId, AbantoIpcEnvelope, AbantoIpcError, AbantoIpcHeader,
    AbantoIpcKind, AbantoQueuePolicy, AbantoSharedWindow, ABANTO_IPC_ENVELOPE_MAGIC,
    ABANTO_IPC_MAX_ATTACHED_CAPS, ABANTO_IPC_MAX_INLINE_BYTES, ABANTO_IPC_TIMEOUT_POLL,
    ABANTO_IPC_VERSION_MAJOR, ABANTO_IPC_VERSION_MINOR, ABANTO_SHMEM_FLAG_READ,
    ABANTO_SHMEM_FLAG_WRITE,
};

/// Block I/O operation codes exchanged between `abantofs.adm` and `abanto-nvme.adm`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NvmeIpcOpcode {
    /// Read one or more 4 KiB NVMe logical blocks into a shared DMA window.
    ReadBlocks = 1,
    /// Write one or more 4 KiB NVMe logical blocks from a shared DMA window.
    WriteBlocks = 2,
    /// Flush volatile NVMe write cache to persistent media.
    FlushCache = 3,
    /// Query namespace geometry (block size, LBA count, sector count).
    IdentifyNamespace = 4,
}

/// Fixed 44-byte serialized payload describing a bounded NVMe block request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NvmeBlockIoRequest {
    /// Starting logical block address (LBA).
    pub lba: u64,
    /// Number of 4 KiB blocks to transfer (must be non-zero for read/write).
    pub block_count: u32,
    /// Associated `AFS-ULTIMA` commit generation.
    pub generation: u64,
    /// Zero-copy shared memory window backing the transfer buffer.
    pub window: AbantoSharedWindow,
}

/// Stateless zero-heap IPC client targeting the isolated `abanto-nvme.adm` endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NvmeIpcClient {
    fs_endpoint: AbantoEndpointId,
    nvme_endpoint: AbantoEndpointId,
    nvme_cap: AbantoCapToken,
    next_corr_id: u64,
}

impl NvmeIpcClient {
    /// Binds an `abantofs.adm` client to a live `abanto-nvme.adm` Ring-3 endpoint.
    pub fn bind(
        fs_endpoint: AbantoEndpointId,
        nvme_endpoint: AbantoEndpointId,
        nvme_cap: AbantoCapToken,
    ) -> Result<Self, AbantoIpcError> {
        if !fs_endpoint.is_valid() || !nvme_endpoint.is_valid() {
            return Err(AbantoIpcError::EndpointClosed);
        }
        if nvme_cap == AbantoCapToken::EMPTY {
            return Err(AbantoIpcError::PermissionDenied);
        }
        Ok(Self {
            fs_endpoint,
            nvme_endpoint,
            nvme_cap,
            next_corr_id: 1,
        })
    }

    /// Builds a validated zero-copy `ReadBlocks` or `WriteBlocks` IPC envelope for `abanto-nvme.adm`.
    pub fn build_block_io_envelope(
        &mut self,
        opcode: NvmeIpcOpcode,
        req: NvmeBlockIoRequest,
    ) -> Result<AbantoIpcEnvelope, AbantoIpcError> {
        match opcode {
            NvmeIpcOpcode::ReadBlocks => {
                if req.block_count == 0
                    || !req.window.is_borrowed()
                    || (req.window.access_flags & ABANTO_SHMEM_FLAG_WRITE) == 0
                {
                    return Err(AbantoIpcError::InvalidMemoryWindow);
                }
                req.window.validate()?;
            }
            NvmeIpcOpcode::WriteBlocks => {
                if req.block_count == 0
                    || !req.window.is_borrowed()
                    || (req.window.access_flags & ABANTO_SHMEM_FLAG_READ) == 0
                {
                    return Err(AbantoIpcError::InvalidMemoryWindow);
                }
                req.window.validate()?;
            }
            NvmeIpcOpcode::FlushCache | NvmeIpcOpcode::IdentifyNamespace => {}
        }

        let corr = self.next_corr_id;
        self.next_corr_id = self.next_corr_id.saturating_add(1);

        let mut payload = [0u8; ABANTO_IPC_MAX_INLINE_BYTES];
        let lba_b = req.lba.to_le_bytes();
        let cnt_b = req.block_count.to_le_bytes();
        let gen_b = req.generation.to_le_bytes();
        let reg_b = req.window.region_handle.to_le_bytes();
        let len_b = req.window.byte_len.to_le_bytes();
        let off_b = req.window.offset.to_le_bytes();

        let mut i = 0usize;
        while i < 8 {
            payload[i] = lba_b[i];
            payload[12 + i] = gen_b[i];
            payload[20 + i] = reg_b[i];
            payload[28 + i] = len_b[i];
            payload[36 + i] = off_b[i];
            i += 1;
        }
        let mut j = 0usize;
        while j < 4 {
            payload[8 + j] = cnt_b[j];
            j += 1;
        }

        let header = AbantoIpcHeader {
            magic: ABANTO_IPC_ENVELOPE_MAGIC,
            version_major: ABANTO_IPC_VERSION_MAJOR,
            version_minor: ABANTO_IPC_VERSION_MINOR,
            kind: AbantoIpcKind::SharedMemoryGrant as u16,
            payload_len: 44,
            cap_count: 1,
            queue_policy: AbantoQueuePolicy::RejectNew as u8,
            flags: 0,
            sender: self.fs_endpoint,
            receiver: self.nvme_endpoint,
            correlation_id: corr,
            timeout_ns: ABANTO_IPC_TIMEOUT_POLL,
            opcode: opcode as u32,
            reserved_pad: 0,
            auth_token: self.nvme_cap,
        };
        header.validate()?;

        let mut caps = [AbantoCapToken::EMPTY; ABANTO_IPC_MAX_ATTACHED_CAPS];
        caps[0] = self.nvme_cap;

        Ok(AbantoIpcEnvelope {
            header,
            caps,
            payload,
        })
    }

    /// Returns the bound Ring-3 `abanto-nvme.adm` endpoint handle.
    #[inline]
    pub const fn nvme_endpoint(&self) -> AbantoEndpointId {
        self.nvme_endpoint
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_ipc_protocol::FLAG_BORROWED;

    #[test]
    fn builds_validated_zero_copy_ipc_request_to_nvme_driver() {
        let mut client = NvmeIpcClient::bind(
            AbantoEndpointId(201), // abantofs.adm
            AbantoEndpointId(100), // abanto-nvme.adm
            AbantoCapToken(77),
        )
        .expect("bind ok");

        let win = AbantoSharedWindow {
            region_handle: 9,
            byte_len: 4096,
            offset: 0,
            access_flags: ABANTO_SHMEM_FLAG_READ | ABANTO_SHMEM_FLAG_WRITE | FLAG_BORROWED,
            reserved: 0,
        };
        let env = client
            .build_block_io_envelope(
                NvmeIpcOpcode::WriteBlocks,
                NvmeBlockIoRequest {
                    lba: 64,
                    block_count: 1,
                    generation: 25,
                    window: win,
                },
            )
            .expect("write ipc ok");

        assert_eq!(env.header.validate(), Ok(()));
        assert_eq!(env.header.receiver, AbantoEndpointId(100));
        assert_eq!(env.header.opcode, NvmeIpcOpcode::WriteBlocks as u32);
    }
}
