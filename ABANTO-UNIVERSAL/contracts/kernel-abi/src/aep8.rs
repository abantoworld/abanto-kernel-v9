// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Contract: abanto-kernel-abi — 32-Byte AEP8 Application Sandbox Contract
// Environment: #![no_std], zero unsafe, zero alloc

//! Canonical 32-byte **`AEP8`** application runtime & sandbox manifest (`Apps != OS`).
//!
//! Enforces strict least-privilege isolation for `.aep` applications executing on
//! either Mode 3 (`abanto-os.aos` + `asutra-gui.aui`) or Mode 4 (directly over
//! `abanto-kernel.akb` + `asutra-gui.aui` with zero `abanto-os.aos`).

use core::mem::{align_of, size_of};

use crate::{AbantoCapRights, AbantoKernelError, MAGIC_AEP8};

/// Exact serialized byte width of [`Aep8SandboxManifest`].
pub const AEP8_SANDBOX_SIZE_BYTES: usize = 32;

/// `AEP8` sandbox schema version.
pub const AEP8_SANDBOX_VERSION: u16 = 8;

/// App supports headless/CLI execution without a GUI compositor.
pub const AEP8_FLAG_HEADLESS_OK: u16 = 1 << 0;
/// App supports Mode 4 Direct Boot directly over `asutra-gui.aui` + `abanto-kernel.akb`.
pub const AEP8_FLAG_DIRECT_GUI_OK: u16 = 1 << 1;
/// App supports Mode 3 execution with `abanto-os.aos` services.
pub const AEP8_FLAG_OS_SERVICES_OK: u16 = 1 << 2;
/// App requires zero persistent storage grants (ephemeral sandbox).
pub const AEP8_FLAG_EPHEMERAL: u16 = 1 << 3;

/// Maximum capability mask an isolated `AEP8` sandbox application may ever request.
///
/// Strictly excludes `MMIO_MAP`, `DMA_MAP`, `IRQ_BIND`, `DOMAIN_SPAWN`,
/// `POWER_CTRL`, `DISPLAY_OWN`, and `INPUT_OWN`.
pub const AEP8_ALLOWED_CAP_MASK: u64 = AbantoCapRights::READ.0
    | AbantoCapRights::WRITE.0
    | AbantoCapRights::EXECUTE.0
    | AbantoCapRights::IPC_SEND.0
    | AbantoCapRights::IPC_RECV.0;

/// Padding-free 32-byte little-endian `AEP8` application sandbox manifest.
///
/// Field layout:
/// - `0..4`: `magic` (`*b"AEP8"`)
/// - `4..6`: `version` (`AEP8_SANDBOX_VERSION == 8`)
/// - `6..8`: `flags` (`AEP8_FLAG_*`)
/// - `8..12`: `app_id` (unique non-zero package identifier)
/// - `12..16`: `entry_offset` (byte offset inside `AEP8` payload, 4-byte aligned)
/// - `16..24`: `requested_caps` (strict subset of [`AEP8_ALLOWED_CAP_MASK`])
/// - `24..28`: `max_mem_pages` (4 KiB page ceiling inside app's isolated `CR3`/`TTBR0`/`satp`)
/// - `28..32`: `max_ipc_endpoints` (bounded IPC endpoint quota `1..=8`)
#[repr(C, align(8))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aep8SandboxManifest {
    /// 4-byte ASCII signature (`*b"AEP8"`).
    pub magic: [u8; 4],
    /// Schema format version (`8`).
    pub version: u16,
    /// Execution mode flags (`AEP8_FLAG_*`).
    pub flags: u16,
    /// Non-zero application identifier.
    pub app_id: u32,
    /// 4-byte aligned entry offset within the `AEP8` executable payload.
    pub entry_offset: u32,
    /// Requested capability rights mask (strictly sandbox-bounded).
    pub requested_caps: u64,
    /// Maximum 4 KiB pages allowed in the app's private address space.
    pub max_mem_pages: u32,
    /// Maximum IPC endpoints the app may hold (`1..=8`).
    pub max_ipc_endpoints: u32,
}

impl Aep8SandboxManifest {
    /// Constructs a canonical 32-byte `AEP8` sandbox manifest.
    pub const fn new(
        app_id: u32,
        flags: u16,
        entry_offset: u32,
        requested_caps: u64,
        max_mem_pages: u32,
        max_ipc_endpoints: u32,
    ) -> Self {
        Self {
            magic: MAGIC_AEP8,
            version: AEP8_SANDBOX_VERSION,
            flags,
            app_id,
            entry_offset,
            requested_caps,
            max_mem_pages,
            max_ipc_endpoints,
        }
    }

    /// Validates strict `AEP8` sandbox confinement rules (`Apps != OS`).
    pub const fn validate(&self) -> Result<(), AbantoKernelError> {
        if self.magic[0] != MAGIC_AEP8[0]
            || self.magic[1] != MAGIC_AEP8[1]
            || self.magic[2] != MAGIC_AEP8[2]
            || self.magic[3] != MAGIC_AEP8[3]
        {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if self.version != AEP8_SANDBOX_VERSION || self.app_id == 0 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if (self.entry_offset & 0x3) != 0 {
            return Err(AbantoKernelError::GranuleMismatch);
        }
        if self.max_mem_pages == 0 || self.max_ipc_endpoints == 0 || self.max_ipc_endpoints > 8 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if (self.requested_caps & !AEP8_ALLOWED_CAP_MASK) != 0 {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        Ok(())
    }

    /// Encodes the 32-byte manifest into little-endian wire bytes (zero `unsafe`).
    pub const fn to_le_bytes(&self) -> [u8; AEP8_SANDBOX_SIZE_BYTES] {
        let ver = self.version.to_le_bytes();
        let fl = self.flags.to_le_bytes();
        let id = self.app_id.to_le_bytes();
        let eo = self.entry_offset.to_le_bytes();
        let rc = self.requested_caps.to_le_bytes();
        let mp = self.max_mem_pages.to_le_bytes();
        let mi = self.max_ipc_endpoints.to_le_bytes();
        [
            self.magic[0],
            self.magic[1],
            self.magic[2],
            self.magic[3],
            ver[0],
            ver[1],
            fl[0],
            fl[1],
            id[0],
            id[1],
            id[2],
            id[3],
            eo[0],
            eo[1],
            eo[2],
            eo[3],
            rc[0],
            rc[1],
            rc[2],
            rc[3],
            rc[4],
            rc[5],
            rc[6],
            rc[7],
            mp[0],
            mp[1],
            mp[2],
            mp[3],
            mi[0],
            mi[1],
            mi[2],
            mi[3],
        ]
    }

    /// Decodes a little-endian 32-byte manifest (zero `unsafe`).
    pub const fn from_le_bytes(b: [u8; AEP8_SANDBOX_SIZE_BYTES]) -> Self {
        Self {
            magic: [b[0], b[1], b[2], b[3]],
            version: u16::from_le_bytes([b[4], b[5]]),
            flags: u16::from_le_bytes([b[6], b[7]]),
            app_id: u32::from_le_bytes([b[8], b[9], b[10], b[11]]),
            entry_offset: u32::from_le_bytes([b[12], b[13], b[14], b[15]]),
            requested_caps: u64::from_le_bytes([
                b[16], b[17], b[18], b[19], b[20], b[21], b[22], b[23],
            ]),
            max_mem_pages: u32::from_le_bytes([b[24], b[25], b[26], b[27]]),
            max_ipc_endpoints: u32::from_le_bytes([b[28], b[29], b[30], b[31]]),
        }
    }
}

// Compile-time exact 32-byte, 8-byte-aligned wire layout locks.
const _: [(); 32] = [(); size_of::<Aep8SandboxManifest>()];
const _: [(); 8] = [(); align_of::<Aep8SandboxManifest>()];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_aep8_sandbox_round_trip_and_blocks_privilege_escalation() {
        let valid = Aep8SandboxManifest::new(
            42,
            AEP8_FLAG_DIRECT_GUI_OK | AEP8_FLAG_EPHEMERAL,
            0x100,
            AbantoCapRights::READ.0 | AbantoCapRights::EXECUTE.0 | AbantoCapRights::IPC_SEND.0,
            64,
            2,
        );
        assert_eq!(valid.validate(), Ok(()));
        let wire = valid.to_le_bytes();
        assert_eq!(wire.len(), 32);
        assert_eq!(Aep8SandboxManifest::from_le_bytes(wire), valid);

        // Hardware/OS capabilities are strictly forbidden inside AEP8 apps.
        for forbidden in [
            AbantoCapRights::MMIO_MAP.0,
            AbantoCapRights::DMA_MAP.0,
            AbantoCapRights::IRQ_BIND.0,
            AbantoCapRights::DOMAIN_SPAWN.0,
            AbantoCapRights::DISPLAY_OWN.0,
            AbantoCapRights::POWER_CTRL.0,
        ] {
            let mut escalated = valid;
            escalated.requested_caps |= forbidden;
            assert_eq!(escalated.validate(), Err(AbantoKernelError::CapabilityDenied));
        }
    }
}
