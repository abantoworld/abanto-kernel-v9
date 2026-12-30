// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-kernel (`abanto-kernel.akb` · Universal HAL · Multi-Bus Discovery)
// Environment: #![no_std], zero unsafe, zero alloc

//! Architecture-neutral multi-bus hardware discovery for `x86_64`, `AArch64`, and `RISC-V 64`:
//! - **PCIe ECAM** configuration space addressing, BAR decoding, and class classification
//! - **ACPI** (`RSDP`, `XSDT`, `MCFG`) table validation and ECAM segment extraction
//! - **Flattened Device-Tree (`FDT`/`DTB`)** header & node scanner (`compatible` FNV-1a hash)
//! - **USB xHCI** root hub port speed/connection & HID interface classification
//!
//! Strict Micro/Hybrid Kernel Boundary:
//! - Emits only bounded [`DiscoveredDeviceRecord`] / [`AbantoPlatformBusMatch`] manifests.
//! - Zero concrete device drivers live inside `abanto-kernel.akb`; matched drivers spawn as
//!   isolated Ring-3 `*.adm` (`ADM8`) domains.

use abanto_driver_api::{AbantoBusMatchKind, AbantoDriverCategory, AbantoPlatformBusMatch};
use abanto_kernel_abi::AbantoKernelError;

use crate::hal::bus::fnv1a_64;

/// Maximum discovered devices recorded in the static boot-time HAL inventory.
pub const MAX_DISCOVERED_DEVICES: usize = 32;

/// Big-endian magic word anchoring a Flattened Device-Tree (`FDT`/`DTB`) blob.
pub const FDT_MAGIC: u32 = 0xD00D_FEED;

/// FDT structure token: begin node.
pub const FDT_BEGIN_NODE: u32 = 0x0000_0001;
/// FDT structure token: end node.
pub const FDT_END_NODE: u32 = 0x0000_0002;
/// FDT structure token: property entry.
pub const FDT_PROP: u32 = 0x0000_0003;
/// FDT structure token: no-op filler.
pub const FDT_NOP: u32 = 0x0000_0004;
/// FDT structure token: end of structure block.
pub const FDT_END: u32 = 0x0000_0009;

/// VirtIO PCI vendor ID (`0x1AF4`).
pub const VIRTIO_PCI_VENDOR: u16 = 0x1AF4;

/// Discovered device descriptor emitted by Universal HAL bus discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiscoveredDeviceRecord {
    /// Architecture-neutral bus match descriptor (`PciDevice`/`DeviceTreeHash`/`AcpiHidHash`).
    pub bus_match: AbantoPlatformBusMatch,
    /// Suggested isolated Ring-3 driver category (`Nvme`, `Usb`, `Gpu`, `Ethernet`, `Audio`, ...).
    pub category: AbantoDriverCategory,
    /// Primary MMIO BAR0 or platform register base physical address.
    pub mmio_base: u64,
    /// Bounded MMIO aperture size in bytes (0 if unspecified by firmware).
    pub mmio_len: u64,
    /// Platform IRQ line / SPI / PLIC source hint.
    pub irq_hint: u32,
    /// PCIe bus/dev/func packed as `(bus << 8) | (dev << 3) | func` (0 for non-PCI).
    pub bdf: u16,
    /// Active record flag.
    pub active: bool,
}

impl DiscoveredDeviceRecord {
    const fn empty() -> Self {
        Self {
            bus_match: AbantoPlatformBusMatch {
                match_kind: AbantoBusMatchKind::GenericPlatform as u16,
                flags: 0,
                vendor_id: 0,
                device_id: 0,
                reserved: 0,
                compat_hash_lo: 0,
                compat_hash_hi: 0,
            },
            category: AbantoDriverCategory::Storage,
            mmio_base: 0,
            mmio_len: 0,
            irq_hint: 0,
            bdf: 0,
            active: false,
        }
    }
}

/// Static zero-heap inventory of discovered platform devices.
#[derive(Clone, Copy, Debug)]
pub struct DiscoveredDeviceTable {
    records: [DiscoveredDeviceRecord; MAX_DISCOVERED_DEVICES],
    count: usize,
}

impl Default for DiscoveredDeviceTable {
    fn default() -> Self {
        Self::new()
    }
}

impl DiscoveredDeviceTable {
    /// Creates an empty platform discovery inventory.
    pub const fn new() -> Self {
        Self {
            records: [DiscoveredDeviceRecord::empty(); MAX_DISCOVERED_DEVICES],
            count: 0,
        }
    }

    /// Inserts one discovered device record into the static table.
    pub fn push(&mut self, mut rec: DiscoveredDeviceRecord) -> Result<usize, AbantoKernelError> {
        if self.count >= MAX_DISCOVERED_DEVICES {
            return Err(AbantoKernelError::OutOfMemory);
        }
        rec.active = true;
        let idx = self.count;
        self.records[idx] = rec;
        self.count += 1;
        Ok(idx)
    }

    /// Number of discovered devices stored.
    #[inline]
    pub const fn len(&self) -> usize {
        self.count
    }

    /// Returns `true` when zero devices are recorded.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Returns the discovered device record at `index`.
    #[inline]
    pub const fn get(&self, index: usize) -> Option<DiscoveredDeviceRecord> {
        if index < self.count {
            Some(self.records[index])
        } else {
            None
        }
    }
}

// ============================================================================
// PCIe ECAM (x86_64, AArch64, RISC-V 64)
// ============================================================================

/// PCIe Enhanced Configuration Access Mechanism (ECAM) window descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PcieEcamWindow {
    /// Physical base address of the ECAM MMIO aperture.
    pub base_phys: u64,
    /// PCI segment group number.
    pub segment: u16,
    /// First bus covered by this aperture.
    pub start_bus: u8,
    /// Last bus covered by this aperture (inclusive).
    pub end_bus: u8,
}

impl PcieEcamWindow {
    /// Computes the exact physical ECAM address for `(bus, dev, func, reg_offset)`.
    pub const fn config_phys_addr(
        &self,
        bus: u8,
        dev: u8,
        func: u8,
        reg_offset: u16,
    ) -> Result<u64, AbantoKernelError> {
        if bus < self.start_bus || bus > self.end_bus || dev >= 32 || func >= 8 || reg_offset >= 4096 {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let rel_bus = (bus - self.start_bus) as u64;
        let offset = (rel_bus << 20)
            | ((dev as u64) << 15)
            | ((func as u64) << 12)
            | ((reg_offset as u64) & 0x0FFF);
        match self.base_phys.checked_add(offset) {
            Some(addr) => Ok(addr),
            None => Err(AbantoKernelError::InvalidArgument),
        }
    }
}

/// Decoded Type-0 PCIe configuration header (first 64 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PcieFunctionHeader {
    /// PCI SIG assigned Vendor ID (`0xFFFF` if unpopulated).
    pub vendor_id: u16,
    /// Vendor assigned Device ID.
    pub device_id: u16,
    /// Base PCI class code (e.g., `0x01` Mass Storage, `0x03` Display).
    pub class_code: u8,
    /// PCI subclass code (e.g., `0x08` NVM Express).
    pub subclass: u8,
    /// Programming interface register (e.g., `0x02` NVMe, `0x30` xHCI).
    pub prog_if: u8,
    /// PCI header type layout identifier (bits `6..0` = `0` for Type-0).
    pub header_type: u8,
    /// Base Address Register 0 raw 32-bit value.
    pub bar0: u32,
    /// Base Address Register 1 (upper 32 bits for 64-bit BAR0).
    pub bar1: u32,
    /// Configured legacy/PIC interrupt line number.
    pub irq_line: u8,
}

#[inline]
const fn le16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

#[inline]
const fn le32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
const fn be32(b: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

/// Parses a 64-byte PCIe config header, returning `None` for empty slots (`vendor_id == 0xFFFF`).
pub const fn parse_pcie_header(cfg: &[u8]) -> Option<PcieFunctionHeader> {
    if cfg.len() < 64 {
        return None;
    }
    let vendor_id = le16(cfg, 0x00);
    if vendor_id == 0xFFFF || vendor_id == 0x0000 {
        return None;
    }
    Some(PcieFunctionHeader {
        vendor_id,
        device_id: le16(cfg, 0x02),
        prog_if: cfg[0x09],
        subclass: cfg[0x0A],
        class_code: cfg[0x0B],
        header_type: cfg[0x0E],
        bar0: le32(cfg, 0x10),
        bar1: le32(cfg, 0x14),
        irq_line: cfg[0x3C],
    })
}

/// Decodes a PCIe MMIO BAR0 (32-bit or 64-bit) into a physical base address.
pub const fn decode_pcie_mmio_bar(bar0: u32, bar1: u32) -> Option<u64> {
    // Bit 0 == 1 means legacy port I/O, not MMIO.
    if (bar0 & 0x01) != 0 {
        return None;
    }
    let bar_type = (bar0 >> 1) & 0x03;
    match bar_type {
        0 => Some((bar0 & 0xFFFF_FFF0) as u64), // 32-bit MMIO
        2 => Some(((bar1 as u64) << 32) | ((bar0 & 0xFFFF_FFF0) as u64)), // 64-bit MMIO
        _ => None,
    }
}

/// Classifies a discovered PCIe function into its canonical Ring-3 `AbantoDriverCategory`.
pub const fn classify_pcie_device(hdr: &PcieFunctionHeader) -> Option<AbantoDriverCategory> {
    // VirtIO modern/transitional fast-path
    if hdr.vendor_id == VIRTIO_PCI_VENDOR {
        return match hdr.device_id {
            0x1000 | 0x1041 => Some(AbantoDriverCategory::Ethernet),
            0x1001 | 0x1042 => Some(AbantoDriverCategory::Storage),
            0x1050 => Some(AbantoDriverCategory::Gpu),
            0x1052 => Some(AbantoDriverCategory::Keyboard),
            _ => None,
        };
    }

    match (hdr.class_code, hdr.subclass, hdr.prog_if) {
        (0x01, 0x08, 0x02) => Some(AbantoDriverCategory::Nvme),
        (0x01, 0x06, _) => Some(AbantoDriverCategory::Sata),
        (0x0C, 0x03, 0x30) => Some(AbantoDriverCategory::Usb), // xHCI
        (0x02, 0x00, _) => Some(AbantoDriverCategory::Ethernet),
        (0x02, 0x80, _) => Some(AbantoDriverCategory::Wifi),
        (0x03, 0x00, _) => Some(AbantoDriverCategory::Gpu),
        (0x04, 0x01, _) | (0x04, 0x03, _) => Some(AbantoDriverCategory::Audio),
        (0x09, _, _) => Some(AbantoDriverCategory::Keyboard),
        _ => None,
    }
}

/// Converts a decoded PCIe header into a [`DiscoveredDeviceRecord`] if supported.
pub const fn pcie_header_to_record(
    bus: u8,
    dev: u8,
    func: u8,
    hdr: &PcieFunctionHeader,
    default_mmio_len: u64,
) -> Option<DiscoveredDeviceRecord> {
    let category = match classify_pcie_device(hdr) {
        Some(c) => c,
        None => return None,
    };
    let mmio_base = match decode_pcie_mmio_bar(hdr.bar0, hdr.bar1) {
        Some(addr) => addr,
        None => 0,
    };
    Some(DiscoveredDeviceRecord {
        bus_match: AbantoPlatformBusMatch {
            match_kind: AbantoBusMatchKind::PciDevice as u16,
            flags: 0,
            vendor_id: hdr.vendor_id as u32,
            device_id: hdr.device_id as u32,
            reserved: 0,
            compat_hash_lo: 0,
            compat_hash_hi: 0,
        },
        category,
        mmio_base,
        mmio_len: if mmio_base != 0 { default_mmio_len } else { 0 },
        irq_hint: hdr.irq_line as u32,
        bdf: ((bus as u16) << 8) | ((dev as u16) << 3) | (func as u16),
        active: true,
    })
}

// ============================================================================
// ACPI (RSDP / SDT / MCFG)
// ============================================================================

/// Validates a standard 8-bit wrapping ACPI table checksum (`sum mod 256 == 0`).
pub const fn acpi_checksum_valid(bytes: &[u8]) -> bool {
    let mut sum: u8 = 0;
    let mut i = 0usize;
    while i < bytes.len() {
        sum = sum.wrapping_add(bytes[i]);
        i += 1;
    }
    sum == 0
}

/// Validates an 8-bit wrapping ACPI checksum over the first `len` bytes (`const fn` safe).
pub const fn acpi_checksum_valid_prefix(bytes: &[u8], len: usize) -> bool {
    if len > bytes.len() {
        return false;
    }
    let mut sum: u8 = 0;
    let mut i = 0usize;
    while i < len {
        sum = sum.wrapping_add(bytes[i]);
        i += 1;
    }
    sum == 0
}

/// Validates an ACPI 2.0+ `RSDP` (`"RSD PTR "`) and extracts its `XSDT` physical address.
pub const fn parse_acpi_rsdp_xsdt(rsdp: &[u8]) -> Option<u64> {
    if rsdp.len() < 36 {
        return None;
    }
    let sig = *b"RSD PTR ";
    let mut i = 0usize;
    while i < 8 {
        if rsdp[i] != sig[i] {
            return None;
        }
        i += 1;
    }
    if !acpi_checksum_valid_prefix(rsdp, 20) {
        return None;
    }
    let rev = rsdp[15];
    if rev < 2 || !acpi_checksum_valid_prefix(rsdp, 36) {
        return None;
    }
    let xsdt_phys = u64::from_le_bytes([
        rsdp[24], rsdp[25], rsdp[26], rsdp[27], rsdp[28], rsdp[29], rsdp[30], rsdp[31],
    ]);
    if xsdt_phys == 0 {
        None
    } else {
        Some(xsdt_phys)
    }
}

/// Parses an ACPI `MCFG` table and returns up to `out.len()` PCIe ECAM apertures.
pub fn parse_acpi_mcfg(mcfg: &[u8], out: &mut [PcieEcamWindow]) -> Result<usize, AbantoKernelError> {
    if mcfg.len() < 44 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    if &mcfg[0..4] != b"MCFG" {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let total_len = le32(mcfg, 4) as usize;
    if total_len < 44 || total_len > mcfg.len() || !acpi_checksum_valid(&mcfg[..total_len]) {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let entries_bytes = total_len - 44;
    let entry_count = entries_bytes / 16;
    let mut written = 0usize;
    let mut i = 0usize;
    while i < entry_count && written < out.len() {
        let off = 44 + i * 16;
        let base_phys = u64::from_le_bytes([
            mcfg[off],
            mcfg[off + 1],
            mcfg[off + 2],
            mcfg[off + 3],
            mcfg[off + 4],
            mcfg[off + 5],
            mcfg[off + 6],
            mcfg[off + 7],
        ]);
        let segment = le16(mcfg, off + 8);
        let start_bus = mcfg[off + 10];
        let end_bus = mcfg[off + 11];
        if base_phys != 0 && start_bus <= end_bus {
            out[written] = PcieEcamWindow {
                base_phys,
                segment,
                start_bus,
                end_bus,
            };
            written += 1;
        }
        i += 1;
    }
    Ok(written)
}

// ============================================================================
// Flattened Device-Tree (FDT / DTB)
// ============================================================================

/// Parsed Flattened Device-Tree header (`AArch64` / `RISC-V 64` platform discovery).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FdtHeader {
    /// Big-endian FDT magic (`0xD00DFEED`).
    pub magic: u32,
    /// Total serialized Device-Tree blob length in bytes.
    pub total_size: u32,
    /// Byte offset to the flattened structure block.
    pub off_dt_struct: u32,
    /// Byte offset to the flattened strings table.
    pub off_dt_strings: u32,
    /// Strings table length in bytes.
    pub size_dt_strings: u32,
    /// Structure block length in bytes.
    pub size_dt_struct: u32,
}

/// Validates and decodes a big-endian `FDT` header (`0xD00DFEED`).
pub const fn parse_fdt_header(dtb: &[u8]) -> Result<FdtHeader, AbantoKernelError> {
    if dtb.len() < 40 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let magic = be32(dtb, 0);
    if magic != FDT_MAGIC {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let total_size = be32(dtb, 4);
    let off_dt_struct = be32(dtb, 8);
    let off_dt_strings = be32(dtb, 12);
    let size_dt_strings = be32(dtb, 32);
    let size_dt_struct = be32(dtb, 36);
    if (total_size as usize) > dtb.len()
        || (off_dt_struct as usize).saturating_add(size_dt_struct as usize) > (total_size as usize)
        || (off_dt_strings as usize).saturating_add(size_dt_strings as usize) > (total_size as usize)
    {
        return Err(AbantoKernelError::InvalidArgument);
    }
    Ok(FdtHeader {
        magic,
        total_size,
        off_dt_struct,
        off_dt_strings,
        size_dt_strings,
        size_dt_struct,
    })
}

fn cstr_slice(bytes: &[u8]) -> &[u8] {
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0 {
            return &bytes[..i];
        }
        i += 1;
    }
    bytes
}

fn classify_fdt_compatible(compat: &[u8]) -> Option<AbantoDriverCategory> {
    if compat == b"virtio,mmio" {
        Some(AbantoDriverCategory::Storage)
    } else if compat == b"generic,xhci" || compat == b"usb-xhci" {
        Some(AbantoDriverCategory::Usb)
    } else if compat == b"pci-host-ecam-generic" {
        Some(AbantoDriverCategory::Pcie)
    } else if compat == b"nvme,controller" {
        Some(AbantoDriverCategory::Nvme)
    } else if compat == b"simple-framebuffer" {
        Some(AbantoDriverCategory::Display)
    } else {
        None
    }
}

/// Scans an FDT structure block for `compatible` properties and appends matched devices.
pub fn scan_fdt_devices(
    dtb: &[u8],
    table: &mut DiscoveredDeviceTable,
) -> Result<usize, AbantoKernelError> {
    let hdr = parse_fdt_header(dtb)?;
    let struct_start = hdr.off_dt_struct as usize;
    let struct_end = struct_start + hdr.size_dt_struct as usize;
    let str_start = hdr.off_dt_strings as usize;
    let str_end = str_start + hdr.size_dt_strings as usize;

    let mut pos = struct_start;
    let mut found = 0usize;
    let mut cur_compat_hash = 0u64;
    let mut cur_cat: Option<AbantoDriverCategory> = None;
    let mut cur_mmio_base = 0u64;
    let mut cur_mmio_len = 0u64;

    while pos + 4 <= struct_end {
        let token = be32(dtb, pos);
        pos += 4;
        match token {
            FDT_BEGIN_NODE => {
                let name = cstr_slice(&dtb[pos..struct_end]);
                pos += (name.len() + 1 + 3) & !3;
                cur_compat_hash = 0;
                cur_cat = None;
                cur_mmio_base = 0;
                cur_mmio_len = 0;
            }
            FDT_PROP => {
                if pos + 8 > struct_end {
                    return Err(AbantoKernelError::InvalidArgument);
                }
                let prop_len = be32(dtb, pos) as usize;
                let name_off = be32(dtb, pos + 4) as usize;
                pos += 8;
                if pos + prop_len > struct_end || str_start + name_off >= str_end {
                    return Err(AbantoKernelError::InvalidArgument);
                }
                let prop_name = cstr_slice(&dtb[str_start + name_off..str_end]);
                let prop_val = &dtb[pos..pos + prop_len];
                pos += (prop_len + 3) & !3;

                if prop_name == b"compatible" {
                    let compat = cstr_slice(prop_val);
                    if let Some(cat) = classify_fdt_compatible(compat) {
                        cur_compat_hash = fnv1a_64(compat);
                        cur_cat = Some(cat);
                    }
                } else if prop_name == b"reg" && prop_len >= 16 {
                    cur_mmio_base = u64::from_be_bytes([
                        prop_val[0], prop_val[1], prop_val[2], prop_val[3],
                        prop_val[4], prop_val[5], prop_val[6], prop_val[7],
                    ]);
                    cur_mmio_len = u64::from_be_bytes([
                        prop_val[8], prop_val[9], prop_val[10], prop_val[11],
                        prop_val[12], prop_val[13], prop_val[14], prop_val[15],
                    ]);
                }
            }
            FDT_END_NODE => {
                if let Some(category) = cur_cat.take() {
                    let _ = table.push(DiscoveredDeviceRecord {
                        bus_match: AbantoPlatformBusMatch {
                            match_kind: AbantoBusMatchKind::DeviceTreeHash as u16,
                            flags: 0,
                            vendor_id: 0,
                            device_id: 0,
                            reserved: 0,
                            compat_hash_lo: cur_compat_hash,
                            compat_hash_hi: 0,
                        },
                        category,
                        mmio_base: cur_mmio_base,
                        mmio_len: cur_mmio_len,
                        irq_hint: 0,
                        bdf: 0,
                        active: true,
                    })?;
                    found += 1;
                }
            }
            FDT_NOP => {}
            FDT_END => break,
            _ => return Err(AbantoKernelError::InvalidArgument),
        }
    }

    Ok(found)
}

// ============================================================================
// USB xHCI Root Hub Port Enumeration
// ============================================================================

/// Negotiated link speed decoded from an xHCI `PORTSC` register.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsbPortSpeed {
    /// Unrecognized or unnegotiated port speed.
    Unknown = 0,
    /// USB 1.1 Full Speed (`12 Mbps`).
    FullSpeed = 1,
    /// USB 1.0 Low Speed (`1.5 Mbps`).
    LowSpeed = 2,
    /// USB 2.0 High Speed (`480 Mbps`).
    HighSpeed = 3,
    /// USB 3.0 SuperSpeed (`5 Gbps`).
    SuperSpeed = 4,
    /// USB 3.1/3.2 SuperSpeedPlus (`10+ Gbps`).
    SuperSpeedPlus = 5,
}

/// Decoded xHCI root hub port status snapshot (`PORTSC`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XhciPortState {
    /// Zero-based xHCI root hub port index.
    pub port_index: u8,
    /// True when Current Connect Status (`CCS`) bit is asserted.
    pub connected: bool,
    /// True when Port Enabled/Disabled (`PED`) bit is asserted.
    pub enabled: bool,
    /// True while Port Reset (`PR`) is in progress.
    pub in_reset: bool,
    /// Negotiated USB port link speed.
    pub speed: UsbPortSpeed,
}

/// Decodes a raw 32-bit xHCI `PORTSC` register value.
pub const fn decode_xhci_portsc(port_index: u8, portsc: u32) -> XhciPortState {
    let speed = match (portsc >> 10) & 0x0F {
        1 => UsbPortSpeed::FullSpeed,
        2 => UsbPortSpeed::LowSpeed,
        3 => UsbPortSpeed::HighSpeed,
        4 => UsbPortSpeed::SuperSpeed,
        5 => UsbPortSpeed::SuperSpeedPlus,
        _ => UsbPortSpeed::Unknown,
    };
    XhciPortState {
        port_index,
        connected: (portsc & (1 << 0)) != 0,
        enabled: (portsc & (1 << 1)) != 0,
        in_reset: (portsc & (1 << 4)) != 0,
        speed,
    }
}

/// Classifies a USB HID interface triplet `(class, subclass, protocol)` to driver category.
pub const fn classify_usb_hid_interface(
    class: u8,
    subclass: u8,
    protocol: u8,
) -> Option<AbantoDriverCategory> {
    if class != 0x03 {
        return None;
    }
    match (subclass, protocol) {
        (1, 1) => Some(AbantoDriverCategory::Keyboard),
        (1, 2) => Some(AbantoDriverCategory::Mouse),
        _ => Some(AbantoDriverCategory::Touchscreen),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcie_ecam_config_address_and_class_classification() {
        let ecam = PcieEcamWindow {
            base_phys: 0xE000_0000,
            segment: 0,
            start_bus: 0,
            end_bus: 15,
        };
        assert_eq!(ecam.config_phys_addr(1, 2, 3, 0x10), Ok(0xE011_3010));

        let mut cfg = [0u8; 64];
        cfg[0x00..0x02].copy_from_slice(&0x8086u16.to_le_bytes());
        cfg[0x02..0x04].copy_from_slice(&0x5845u16.to_le_bytes());
        cfg[0x09] = 0x02; // NVMe prog_if
        cfg[0x0A] = 0x08; // NVM subclass
        cfg[0x0B] = 0x01; // Mass storage
        cfg[0x10..0x14].copy_from_slice(&0xFEB0_0004u32.to_le_bytes()); // 64-bit MMIO BAR
        cfg[0x14..0x18].copy_from_slice(&0x0000_0000u32.to_le_bytes());
        cfg[0x3C] = 11;

        let hdr = parse_pcie_header(&cfg).expect("valid header");
        let rec = pcie_header_to_record(1, 2, 0, &hdr, 0x4000).expect("nvme matched");
        assert_eq!(rec.category, AbantoDriverCategory::Nvme);
        assert_eq!(rec.mmio_base, 0xFEB0_0000);
        assert_eq!(rec.irq_hint, 11);
    }

    #[test]
    fn acpi_mcfg_and_xhci_port_enumeration_work() {
        let mut mcfg = [0u8; 60];
        mcfg[0..4].copy_from_slice(b"MCFG");
        mcfg[4..8].copy_from_slice(&60u32.to_le_bytes());
        mcfg[44..52].copy_from_slice(&0xE000_0000u64.to_le_bytes());
        mcfg[52..54].copy_from_slice(&0u16.to_le_bytes());
        mcfg[54] = 0;
        mcfg[55] = 63;
        let mut sum: u8 = 0;
        for b in &mcfg[..59] {
            sum = sum.wrapping_add(*b);
        }
        mcfg[9] = 0u8.wrapping_sub(sum);

        let mut windows = [PcieEcamWindow {
            base_phys: 0,
            segment: 0,
            start_bus: 0,
            end_bus: 0,
        }; 2];
        assert_eq!(parse_acpi_mcfg(&mcfg, &mut windows), Ok(1));
        assert_eq!(windows[0].base_phys, 0xE000_0000);

        let port = decode_xhci_portsc(1, (4 << 10) | 0x03);
        assert!(port.connected && port.enabled);
        assert_eq!(port.speed, UsbPortSpeed::SuperSpeed);
        assert_eq!(
            classify_usb_hid_interface(0x03, 1, 1),
            Some(AbantoDriverCategory::Keyboard)
        );
    }

    #[test]
    fn fdt_scanner_extracts_virtio_mmio_device() {
        // Minimal valid DTB with root -> node "virtio_mmio@a000000" -> compatible + reg
        let mut dtb = [0u8; 160];
        let strings = b"compatible\0reg\0";
        let struct_off = 40usize;
        let mut p = struct_off;

        dtb[p..p + 4].copy_from_slice(&FDT_BEGIN_NODE.to_be_bytes());
        p += 4;
        dtb[p..p + 4].copy_from_slice(b"\0\0\0\0");
        p += 4;

        dtb[p..p + 4].copy_from_slice(&FDT_BEGIN_NODE.to_be_bytes());
        p += 4;
        let name = b"virtio\0\0";
        dtb[p..p + 8].copy_from_slice(name);
        p += 8;

        // compatible = "virtio,mmio\0"
        dtb[p..p + 4].copy_from_slice(&FDT_PROP.to_be_bytes());
        p += 4;
        dtb[p..p + 4].copy_from_slice(&12u32.to_be_bytes());
        p += 4;
        dtb[p..p + 4].copy_from_slice(&0u32.to_be_bytes());
        p += 4;
        dtb[p..p + 12].copy_from_slice(b"virtio,mmio\0");
        p += 12;

        // reg = (0x0A00_0000, 0x0200)
        dtb[p..p + 4].copy_from_slice(&FDT_PROP.to_be_bytes());
        p += 4;
        dtb[p..p + 4].copy_from_slice(&16u32.to_be_bytes());
        p += 4;
        dtb[p..p + 4].copy_from_slice(&11u32.to_be_bytes());
        p += 4;
        dtb[p..p + 8].copy_from_slice(&0x0A00_0000u64.to_be_bytes());
        p += 8;
        dtb[p..p + 8].copy_from_slice(&0x200u64.to_be_bytes());
        p += 8;

        dtb[p..p + 4].copy_from_slice(&FDT_END_NODE.to_be_bytes());
        p += 4;
        dtb[p..p + 4].copy_from_slice(&FDT_END_NODE.to_be_bytes());
        p += 4;
        dtb[p..p + 4].copy_from_slice(&FDT_END.to_be_bytes());
        p += 4;

        let struct_size = p - struct_off;
        let str_off = p;
        dtb[str_off..str_off + strings.len()].copy_from_slice(strings);
        let total = str_off + strings.len();

        dtb[0..4].copy_from_slice(&FDT_MAGIC.to_be_bytes());
        dtb[4..8].copy_from_slice(&(total as u32).to_be_bytes());
        dtb[8..12].copy_from_slice(&(struct_off as u32).to_be_bytes());
        dtb[12..16].copy_from_slice(&(str_off as u32).to_be_bytes());
        dtb[32..36].copy_from_slice(&(strings.len() as u32).to_be_bytes());
        dtb[36..40].copy_from_slice(&(struct_size as u32).to_be_bytes());

        let mut table = DiscoveredDeviceTable::new();
        assert_eq!(scan_fdt_devices(&dtb[..total], &mut table), Ok(1));
        let rec = table.get(0).expect("device found");
        assert_eq!(rec.mmio_base, 0x0A00_0000);
        assert_eq!(rec.mmio_len, 0x200);
    }
}
