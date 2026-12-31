// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-bridge` zero-copy AUIR 0xFFFF runtime binder)
// Environment: #![no_std], zero unsafe, zero alloc

//! Zero-copy **`abanto-bridge`** binding single universal **Abanto-UIR (`AUIR`,
//! `target_arch = 0xFFFF`)** artifacts (`abanto-os.aos`, `asutra-gui.aui`, `*.adm`, `*.aep`)
//! to the executing host CPU (`x86_64`, `AArch64`, or `RISC-V 64`).

use abanto_kernel_abi::{
    resolve_auir_section, AbantoArchId, AbantoKernelError, AuirHeader, AuirSectionKind,
    AUIR_TARGET_ARCH_UNIVERSAL,
};

/// Zero-copy view into an `AUIR` (`0xFFFF`) section bound for the executing host CPU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BridgeBoundImage<'a> {
    /// Verified universal `AUIR` header (`target_arch == 0xFFFF`).
    pub header: AuirHeader,
    /// Matched section classification (`NativeSlice` fast-path or `UniversalIr` fallback).
    pub section_kind: AuirSectionKind,
    /// Host CPU architecture ID or `0xFFFF` for pure universal IR.
    pub resolved_arch_id: u16,
    /// Zero-copy slice borrowing directly from the backing container memory.
    pub payload: &'a [u8],
}

impl<'a> BridgeBoundImage<'a> {
    /// Returns `true` when `abanto-bridge` bound a pre-lowered native slice matching `host_arch`.
    #[inline]
    pub const fn is_native_fastpath(&self) -> bool {
        self.resolved_arch_id != AUIR_TARGET_ARCH_UNIVERSAL
    }
}

/// Validates a single universal `AUIR` (`0xFFFF`) binary (magic + version + CRC-32)
/// and binds the host CPU execution slice zero-copy.
pub fn bind_universal_auir(
    container: &[u8],
    host_arch: AbantoArchId,
) -> Result<BridgeBoundImage<'_>, AbantoKernelError> {
    let (header, entry, payload) = resolve_auir_section(container, host_arch as u16)?;
    let section_kind = match entry.section_kind {
        1 => AuirSectionKind::UniversalIr,
        2 => AuirSectionKind::NativeSlice,
        3 => AuirSectionKind::Manifest,
        _ => return Err(AbantoKernelError::InvalidArgument),
    };
    Ok(BridgeBoundImage {
        header,
        section_kind,
        resolved_arch_id: entry.arch_id,
        payload,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_kernel_abi::{
        auir_crc32_with_zeroed_field, AUIR_FORMAT_VERSION, AUIR_HEADER_BYTES, AUIR_MAGIC,
        AUIR_SECTION_ENTRY_BYTES,
    };

    #[test]
    fn binds_single_universal_auir_file_across_all_three_arches() {
        let mut buf = [0u8; 160];
        let ir = b"UIR0";
        let x64 = b"ELF64X64";
        let aa64 = b"ELF64A64";
        let rv64 = b"ELF64R64";

        let dir_bytes = 4 * AUIR_SECTION_ENTRY_BYTES;
        let off_ir = (AUIR_HEADER_BYTES + dir_bytes) as u64;
        let off_x64 = off_ir + ir.len() as u64;
        let off_aa64 = off_x64 + x64.len() as u64;
        let off_rv64 = off_aa64 + aa64.len() as u64;
        let total = (off_rv64 + rv64.len() as u64) as u32;

        buf[0..4].copy_from_slice(&AUIR_MAGIC);
        buf[4..6].copy_from_slice(&AUIR_FORMAT_VERSION.to_le_bytes());
        buf[6..8].copy_from_slice(&AUIR_TARGET_ARCH_UNIVERSAL.to_le_bytes());
        buf[8..10].copy_from_slice(&2u16.to_le_bytes());
        buf[12..16].copy_from_slice(&0x0001_0001u32.to_le_bytes());
        buf[16..20].copy_from_slice(&4u32.to_le_bytes());
        buf[24..28].copy_from_slice(&total.to_le_bytes());

        let entries: [(u16, u16, u64, &[u8]); 4] = [
            (AUIR_TARGET_ARCH_UNIVERSAL, 1, off_ir, ir),
            (1, 2, off_x64, x64),
            (2, 2, off_aa64, aa64),
            (3, 2, off_rv64, rv64),
        ];
        for (idx, (arch_id, sk, off, data)) in entries.iter().enumerate() {
            let e = AUIR_HEADER_BYTES + idx * AUIR_SECTION_ENTRY_BYTES;
            buf[e..e + 2].copy_from_slice(&arch_id.to_le_bytes());
            buf[e + 2..e + 4].copy_from_slice(&sk.to_le_bytes());
            buf[e + 8..e + 16].copy_from_slice(&off.to_le_bytes());
            buf[e + 16..e + 24].copy_from_slice(&(data.len() as u64).to_le_bytes());
            let s = *off as usize;
            buf[s..s + data.len()].copy_from_slice(data);
        }
        let crc = auir_crc32_with_zeroed_field(&buf[..total as usize]);
        buf[28..32].copy_from_slice(&crc.to_le_bytes());

        let bx = bind_universal_auir(&buf, AbantoArchId::X86_64).expect("x64");
        assert!(bx.is_native_fastpath());
        assert_eq!(bx.payload, x64);
        let ba = bind_universal_auir(&buf, AbantoArchId::AArch64).expect("aa64");
        assert_eq!(ba.payload, aa64);
        let br = bind_universal_auir(&buf, AbantoArchId::RiscV64).expect("rv64");
        assert_eq!(br.payload, rv64);
    }
}
