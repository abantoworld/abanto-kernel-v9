// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Crate: abanto-boot-manager (Hardware Bootstrap Layer — Fast UEFI #![no_std] Core)
// Environment: #![no_std], zero heap, zero external crates

//! Pure `#![no_std]`, zero-heap UEFI bootstrap helpers for `BOOTX64.EFI` and `BOOTAA64.EFI`.
//!
//! Provides:
//! - Minimal UEFI 2.x ABI definitions (`EfiGuid`, `EfiSystemTable`, `EfiBootServices`,
//!   `EfiSimpleFileSystemProtocol`, `EfiFileProtocol`, `EfiGraphicsOutputProtocol`,
//!   `EfiLoadedImageProtocol`, `EfiMemoryDescriptor`) with zero external dependencies.
//! - Fast single-pass ELF64 `PT_LOAD` validator and 32-byte `AKB8`/`AOS8`/`AUI8`/`AEP8`
//!   envelope scanner (`inspect_elf64_image`).
//! - Fast UEFI memory-map normalizer (`normalize_uefi_memory_map`) collapsing adjacent
//!   compatible regions into a fixed static `[AbantoMemoryRegion; MAX_BOOT_MEMORY_REGIONS]`.
//! - Fast single universal `AUIR` (`target_arch = 0xFFFF`) section extractor (`extract_auir_slice`)
//!   and Polyglot `FATK+FATM` kernel container reader (`extract_fatm_elf`) so the loader boots
//!   one universal file set (`\BOOT\ABANTKRN.AKB`, `\ABANTO\{OS.AOS, GUI.AUI, APP.AEP}`).
//! - Arch-specific slot constants matching `abanto-kernel`'s `HW_SLOTS` physical layout.

use core::ffi::c_void;

use abanto_kernel_abi::{
    resolve_auir_section, AbantoArchId, AbantoArtifact8Kind, AbantoEnvelope8, AbantoKernelError,
    AbantoMemoryKind, AbantoMemoryRegion, ENVELOPE8_FORMAT_VERSION, ENVELOPE8_SIZE_BYTES,
};

use crate::memory_map::MAX_BOOT_MEMORY_REGIONS;

/// Canonical UEFI `EFI_STATUS` success code (`0`).
pub const EFI_SUCCESS: usize = 0;

/// UEFI high-bit error flag for 64-bit targets.
pub const EFI_ERROR_BIT: usize = 1usize << 63;

/// UEFI status code indicating a caller-supplied buffer is too small.
pub const EFI_BUFFER_TOO_SMALL: usize = EFI_ERROR_BIT | 5;

/// UEFI allocation type: allocate any available page range.
pub const EFI_ALLOCATE_ANY_PAGES: u32 = 0;

/// UEFI allocation type: allocate pages at or below a specified physical address.
pub const EFI_ALLOCATE_MAX_ADDRESS: u32 = 1;

/// UEFI allocation type: allocate pages at an exact physical address.
pub const EFI_ALLOCATE_ADDRESS: u32 = 2;

/// UEFI memory type: executable bootloader code (`EfiLoaderCode`).
pub const EFI_LOADER_CODE: u32 = 1;

/// UEFI memory type: bootloader data (`EfiLoaderData`).
pub const EFI_LOADER_DATA: u32 = 2;

/// UEFI memory type: boot services code (`EfiBootServicesCode`).
pub const EFI_BOOT_SERVICES_CODE: u32 = 3;

/// UEFI memory type: boot services data (`EfiBootServicesData`).
pub const EFI_BOOT_SERVICES_DATA: u32 = 4;

/// UEFI memory type: conventional usable RAM (`EfiConventionalMemory`).
pub const EFI_CONVENTIONAL_MEMORY: u32 = 7;

/// UEFI memory type: ACPI reclaimable tables (`EfiACPIReclaimMemory`).
pub const EFI_ACPI_RECLAIM_MEMORY: u32 = 9;

/// UEFI memory type: ACPI non-volatile storage (`EfiACPIMemoryNVS`).
pub const EFI_ACPI_MEMORY_NVS: u32 = 10;

/// UEFI memory type: MMIO region (`EfiMemoryMappedIO`).
pub const EFI_MEMORY_MAPPED_IO: u32 = 11;

/// UEFI memory type: MMIO port space (`EfiMemoryMappedIOPortSpace`).
pub const EFI_MEMORY_MAPPED_IO_PORT_SPACE: u32 = 12;

/// UEFI `EFI_FILE_MODE_READ` flag.
pub const EFI_FILE_MODE_READ: u64 = 0x0000_0000_0000_0001;

/// UEFI page size (4 KiB).
pub const EFI_PAGE_SIZE: u64 = 4096;

/// ELF64 machine code for `x86_64` (`EM_X86_64`).
pub const ELF_MACHINE_X86_64: u16 = 0x003E;

/// ELF64 machine code for `AArch64` (`EM_AARCH64`).
pub const ELF_MACHINE_AARCH64: u16 = 0x00B7;

/// ELF64 `PT_LOAD` program header type.
pub const ELF_PT_LOAD: u32 = 1;

/// ELF64 segment flag: readable (`PF_R`).
pub const ELF_PF_R: u32 = 0x4;

/// ELF64 segment flag: writable (`PF_W`).
pub const ELF_PF_W: u32 = 0x2;

/// ELF64 segment flag: executable (`PF_X`).
pub const ELF_PF_X: u32 = 0x1;

/// Maximum `PT_LOAD` segments inspected per kernel ELF64 image.
pub const MAX_ELF_LOAD_SEGMENTS: usize = 8;

/// Fixed physical slot layout synchronized with `abanto-kernel` `HW_SLOTS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UefiArchSlots {
    /// Target architecture ID.
    pub arch: AbantoArchId,
    /// Expected ELF64 `e_machine` value.
    pub elf_machine: u16,
    /// Physical address where `abanto-os.aos` is placed.
    pub aos_slot_phys: u64,
    /// Physical address where `asutra-gui.aui` is placed.
    pub aui_slot_phys: u64,
    /// Physical address where `hello-world.aep` is placed.
    pub aep_slot_phys: u64,
    /// Default primary interrupt controller MMIO base (`xAPIC` / `GIC`).
    pub irq_primary_phys: u64,
    /// Optional secondary interrupt controller MMIO base (`GIC` redistributor or `0`).
    pub irq_secondary_phys: u64,
    /// Maximum physical address ceiling for low handoff/page-table allocations.
    pub low_alloc_max_phys: u64,
}

/// Returns the fixed fast-boot slot layout for `x86_64`.
pub const X86_64_UEFI_SLOTS: UefiArchSlots = UefiArchSlots {
    arch: AbantoArchId::X86_64,
    elf_machine: ELF_MACHINE_X86_64,
    aos_slot_phys: 0x0200_0000,
    aui_slot_phys: 0x0240_0000,
    aep_slot_phys: 0x0280_0000,
    irq_primary_phys: 0xFEE0_0000,
    irq_secondary_phys: 0,
    low_alloc_max_phys: 0x3F00_0000,
};

/// Returns the fixed fast-boot slot layout for `AArch64`.
pub const AARCH64_UEFI_SLOTS: UefiArchSlots = UefiArchSlots {
    arch: AbantoArchId::AArch64,
    elf_machine: ELF_MACHINE_AARCH64,
    aos_slot_phys: 0x4200_0000,
    aui_slot_phys: 0x4240_0000,
    aep_slot_phys: 0x4280_0000,
    irq_primary_phys: 0x0800_0000,
    irq_secondary_phys: 0x080A_0000,
    low_alloc_max_phys: 0x7F00_0000,
};

/// Canonical 128-bit UEFI GUID structure.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EfiGuid {
    /// Low 32-bit time field.
    pub data1: u32,
    /// Mid 16-bit time field.
    pub data2: u16,
    /// High 16-bit time/version field.
    pub data3: u16,
    /// Trailing 8 bytes (clock sequence + node).
    pub data4: [u8; 8],
}

/// `EFI_LOADED_IMAGE_PROTOCOL_GUID` (`5B1B31A1-9562-11D2-8E3F-00A0C969723B`).
pub const EFI_LOADED_IMAGE_PROTOCOL_GUID: EfiGuid = EfiGuid {
    data1: 0x5B1B_31A1,
    data2: 0x9562,
    data3: 0x11D2,
    data4: [0x8E, 0x3F, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B],
};

/// `EFI_SIMPLE_FILE_SYSTEM_PROTOCOL_GUID` (`964E5B22-6459-11D2-8E39-00A0C969723B`).
pub const EFI_SIMPLE_FILE_SYSTEM_PROTOCOL_GUID: EfiGuid = EfiGuid {
    data1: 0x964E_5B22,
    data2: 0x6459,
    data3: 0x11D2,
    data4: [0x8E, 0x39, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B],
};

/// `EFI_GRAPHICS_OUTPUT_PROTOCOL_GUID` (`9042A9DE-23DC-4A38-96FB-7ADED080516A`).
pub const EFI_GRAPHICS_OUTPUT_PROTOCOL_GUID: EfiGuid = EfiGuid {
    data1: 0x9042_A9DE,
    data2: 0x23DC,
    data3: 0x4A38,
    data4: [0x96, 0xFB, 0x7A, 0xDE, 0xD0, 0x80, 0x51, 0x6A],
};

/// `EFI_ACPI_20_TABLE_GUID` (`8868E871-E4F1-11D3-BC22-0080C73C8881`).
pub const EFI_ACPI_20_TABLE_GUID: EfiGuid = EfiGuid {
    data1: 0x8868_E871,
    data2: 0xE4F1,
    data3: 0x11D3,
    data4: [0xBC, 0x22, 0x00, 0x80, 0xC7, 0x3C, 0x88, 0x81],
};

/// `EFI_DTB_TABLE_GUID` (`B1B621D5-F19C-41A5-830B-D9152C69AAE0`).
pub const EFI_DTB_TABLE_GUID: EfiGuid = EfiGuid {
    data1: 0xB1B6_21D5,
    data2: 0xF19C,
    data3: 0x41A5,
    data4: [0x83, 0x0B, 0xD9, 0x15, 0x2C, 0x69, 0xAA, 0xE0],
};

/// UEFI `EFI_TABLE_HEADER`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EfiTableHeader {
    /// Table signature.
    pub signature: u64,
    /// UEFI revision.
    pub revision: u32,
    /// Header byte size.
    pub header_size: u32,
    /// CRC-32 checksum.
    pub crc32: u32,
    /// Reserved (must be zero).
    pub reserved: u32,
}

/// UEFI `EFI_CONFIGURATION_TABLE` entry.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EfiConfigurationTable {
    /// Vendor table identifier GUID.
    pub vendor_guid: EfiGuid,
    /// Physical pointer to vendor table (ACPI RSDP or FDT/DTB).
    pub vendor_table: *const c_void,
}

/// UEFI `EFI_MEMORY_DESCRIPTOR`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EfiMemoryDescriptor {
    /// UEFI memory type (`EFI_*`).
    pub mem_type: u32,
    /// Explicit ABI padding.
    pub pad: u32,
    /// Physical base address (4 KiB aligned).
    pub physical_start: u64,
    /// Virtual base address.
    pub virtual_start: u64,
    /// Number of 4 KiB pages.
    pub number_of_pages: u64,
    /// Memory cache/protection attribute mask.
    pub attribute: u64,
}

/// Minimal `EFI_SIMPLE_TEXT_OUTPUT_PROTOCOL` prefix.
#[repr(C)]
#[derive(Debug)]
pub struct EfiSimpleTextOutputProtocol {
    /// Protocol `Reset` pointer (unused in fast path).
    pub reset: *const c_void,
    /// Outputs a NUL-terminated UTF-16LE string to firmware console.
    pub output_string: extern "efiapi" fn(*mut EfiSimpleTextOutputProtocol, *const u16) -> usize,
}

/// Minimal `EFI_LOADED_IMAGE_PROTOCOL` layout needed to grab the boot device handle.
#[repr(C)]
#[derive(Debug)]
pub struct EfiLoadedImageProtocol {
    /// Revision.
    pub revision: u32,
    /// Parent handle.
    pub parent_handle: *mut c_void,
    /// System table pointer.
    pub system_table: *mut c_void,
    /// Boot filesystem device handle.
    pub device_handle: *mut c_void,
}

/// Minimal `EFI_GRAPHICS_OUTPUT_MODE_INFORMATION`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EfiGopModeInfo {
    /// Info version.
    pub version: u32,
    /// Horizontal pixel resolution.
    pub horizontal_resolution: u32,
    /// Vertical pixel resolution.
    pub vertical_resolution: u32,
    /// Pixel format enum.
    pub pixel_format: u32,
    /// Pixel bitmask (red).
    pub red_mask: u32,
    /// Pixel bitmask (green).
    pub green_mask: u32,
    /// Pixel bitmask (blue).
    pub blue_mask: u32,
    /// Pixel bitmask (reserved).
    pub reserved_mask: u32,
    /// Pixels per scanline.
    pub pixels_per_scan_line: u32,
}

/// Minimal `EFI_GRAPHICS_OUTPUT_PROTOCOL_MODE`.
#[repr(C)]
#[derive(Debug)]
pub struct EfiGopMode {
    /// Total mode count.
    pub max_mode: u32,
    /// Current mode index.
    pub mode: u32,
    /// Pointer to current mode info.
    pub info: *const EfiGopModeInfo,
    /// Size of info structure in bytes.
    pub size_of_info: usize,
    /// Linear framebuffer physical address.
    pub frame_buffer_base: u64,
    /// Linear framebuffer byte size.
    pub frame_buffer_size: usize,
}

/// Minimal `EFI_GRAPHICS_OUTPUT_PROTOCOL`.
#[repr(C)]
#[derive(Debug)]
pub struct EfiGraphicsOutputProtocol {
    /// `QueryMode` function pointer (unused in fast path).
    pub query_mode: *const c_void,
    /// `SetMode` function pointer (unused in fast path).
    pub set_mode: *const c_void,
    /// `Blt` function pointer (unused in fast path).
    pub blt: *const c_void,
    /// Active GOP mode descriptor.
    pub mode: *mut EfiGopMode,
}

/// Minimal `EFI_FILE_PROTOCOL` subset (`open`, `close`, `read`).
#[repr(C)]
#[derive(Debug)]
pub struct EfiFileProtocol {
    /// Protocol revision.
    pub revision: u64,
    /// Opens a file relative to this directory/volume handle.
    pub open: extern "efiapi" fn(
        *mut EfiFileProtocol,
        *mut *mut EfiFileProtocol,
        *const u16,
        u64,
        u64,
    ) -> usize,
    /// Closes this file handle.
    pub close: extern "efiapi" fn(*mut EfiFileProtocol) -> usize,
    /// `Delete` function pointer (unused).
    pub delete: *const c_void,
    /// Reads up to `*buffer_size` bytes sequentially from the file.
    pub read: extern "efiapi" fn(*mut EfiFileProtocol, *mut usize, *mut c_void) -> usize,
}

/// Minimal `EFI_SIMPLE_FILE_SYSTEM_PROTOCOL`.
#[repr(C)]
#[derive(Debug)]
pub struct EfiSimpleFileSystemProtocol {
    /// Protocol revision.
    pub revision: u64,
    /// Opens the root directory of the FAT32 ESP volume.
    pub open_volume: extern "efiapi" fn(
        *mut EfiSimpleFileSystemProtocol,
        *mut *mut EfiFileProtocol,
    ) -> usize,
}

/// Minimal `EFI_BOOT_SERVICES` table preserving exact UEFI 2.x slot offsets.
#[repr(C)]
#[derive(Debug)]
pub struct EfiBootServices {
    /// Standard UEFI table header.
    pub hdr: EfiTableHeader,
    /// `RaiseTPL`.
    pub raise_tpl: *const c_void,
    /// `RestoreTPL`.
    pub restore_tpl: *const c_void,
    /// `AllocatePages`.
    pub allocate_pages: extern "efiapi" fn(u32, u32, usize, *mut u64) -> usize,
    /// `FreePages`.
    pub free_pages: extern "efiapi" fn(u64, usize) -> usize,
    /// `GetMemoryMap`.
    pub get_memory_map: extern "efiapi" fn(
        *mut usize,
        *mut EfiMemoryDescriptor,
        *mut usize,
        *mut usize,
        *mut u32,
    ) -> usize,
    /// `AllocatePool`.
    pub allocate_pool: *const c_void,
    /// `FreePool`.
    pub free_pool: *const c_void,
    /// `CreateEvent`.
    pub create_event: *const c_void,
    /// `SetTimer`.
    pub set_timer: *const c_void,
    /// `WaitForEvent`.
    pub wait_for_event: *const c_void,
    /// `SignalEvent`.
    pub signal_event: *const c_void,
    /// `CloseEvent`.
    pub close_event: *const c_void,
    /// `CheckEvent`.
    pub check_event: *const c_void,
    /// `InstallProtocolInterface`.
    pub install_protocol_interface: *const c_void,
    /// `ReinstallProtocolInterface`.
    pub reinstall_protocol_interface: *const c_void,
    /// `UninstallProtocolInterface`.
    pub uninstall_protocol_interface: *const c_void,
    /// `HandleProtocol`.
    pub handle_protocol:
        extern "efiapi" fn(*mut c_void, *const EfiGuid, *mut *mut c_void) -> usize,
    /// Reserved slot.
    pub reserved: *const c_void,
    /// `RegisterProtocolNotify`.
    pub register_protocol_notify: *const c_void,
    /// `LocateHandle`.
    pub locate_handle: *const c_void,
    /// `LocateDevicePath`.
    pub locate_device_path: *const c_void,
    /// `InstallConfigurationTable`.
    pub install_configuration_table: *const c_void,
    /// `LoadImage`.
    pub load_image: *const c_void,
    /// `StartImage`.
    pub start_image: *const c_void,
    /// `Exit`.
    pub exit: *const c_void,
    /// `UnloadImage`.
    pub unload_image: *const c_void,
    /// `ExitBootServices`.
    pub exit_boot_services: extern "efiapi" fn(*mut c_void, usize) -> usize,
    /// `GetNextMonotonicCount`.
    pub get_next_monotonic_count: *const c_void,
    /// `Stall`.
    pub stall: *const c_void,
    /// `SetWatchdogTimer`.
    pub set_watchdog_timer: extern "efiapi" fn(usize, u64, usize, *const u16) -> usize,
    /// `ConnectController`.
    pub connect_controller: *const c_void,
    /// `DisconnectController`.
    pub disconnect_controller: *const c_void,
    /// `OpenProtocol`.
    pub open_protocol: *const c_void,
    /// `CloseProtocol`.
    pub close_protocol: *const c_void,
    /// `OpenProtocolInformation`.
    pub open_protocol_information: *const c_void,
    /// `ProtocolsPerHandle`.
    pub protocols_per_handle: *const c_void,
    /// `LocateHandleBuffer`.
    pub locate_handle_buffer: *const c_void,
    /// `LocateProtocol`.
    pub locate_protocol:
        extern "efiapi" fn(*const EfiGuid, *mut c_void, *mut *mut c_void) -> usize,
}

/// Minimal `EFI_SYSTEM_TABLE` matching UEFI 2.x ABI.
#[repr(C)]
#[derive(Debug)]
pub struct EfiSystemTable {
    /// Standard UEFI table header.
    pub hdr: EfiTableHeader,
    /// Firmware vendor UTF-16 string pointer.
    pub firmware_vendor: *const u16,
    /// Firmware revision.
    pub firmware_revision: u32,
    /// Console input handle.
    pub console_in_handle: *mut c_void,
    /// Console input protocol.
    pub con_in: *mut c_void,
    /// Console output handle.
    pub console_out_handle: *mut c_void,
    /// Console output protocol.
    pub con_out: *mut EfiSimpleTextOutputProtocol,
    /// Standard error handle.
    pub std_err_handle: *mut c_void,
    /// Standard error protocol.
    pub std_err: *mut EfiSimpleTextOutputProtocol,
    /// Runtime services pointer.
    pub runtime_services: *mut c_void,
    /// Boot services pointer.
    pub boot_services: *mut EfiBootServices,
    /// Number of configuration table entries.
    pub number_of_table_entries: usize,
    /// Pointer to configuration table array.
    pub configuration_table: *const EfiConfigurationTable,
}

/// Decoded ELF64 `PT_LOAD` segment bounds for zero-allocation kernel loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElfLoadSegment {
    /// Byte offset inside the ELF file.
    pub file_offset: u64,
    /// Physical destination address (`p_paddr`).
    pub phys_addr: u64,
    /// Bytes to copy from file (`p_filesz`).
    pub file_size: u64,
    /// Total bytes reserved in memory (`p_memsz >= p_filesz`).
    pub mem_size: u64,
    /// Segment permission flags (`PF_R | PF_W | PF_X`).
    pub flags: u32,
}

/// Parsed ELF64 image summary + validated 32-byte [`AbantoEnvelope8`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedElf64Image {
    /// Entry-point address (`e_entry`).
    pub entry_addr: u64,
    /// Architecture machine code (`e_machine`).
    pub elf_machine: u16,
    /// Number of valid `PT_LOAD` entries populated in `segments`.
    pub segment_count: usize,
    /// Validated `PT_LOAD` segments.
    pub segments: [ElfLoadSegment; MAX_ELF_LOAD_SEGMENTS],
    /// Decoded 32-byte canonical envelope discovered in the ELF image.
    pub envelope: AbantoEnvelope8,
}

/// Fast single-pass ELF64 validator: checks header, `e_machine`, strict W^X on every
/// `PT_LOAD` segment (no `PF_W | PF_X`), bounds checks all segments, and locates the
/// canonical 32-byte [`AbantoEnvelope8`] matching `expected_kind`.
pub fn inspect_elf64_image(
    bytes: &[u8],
    expected_machine: u16,
    expected_kind: AbantoArtifact8Kind,
) -> Result<ParsedElf64Image, AbantoKernelError> {
    if bytes.len() < 64 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    if bytes[0..4] != [0x7F, b'E', b'L', b'F'] || bytes[4] != 2 || bytes[5] != 1 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let elf_machine = u16::from_le_bytes([bytes[18], bytes[19]]);
    if elf_machine != expected_machine {
        return Err(AbantoKernelError::UnsupportedArch);
    }
    let entry_addr = u64::from_le_bytes([
        bytes[24], bytes[25], bytes[26], bytes[27], bytes[28], bytes[29], bytes[30], bytes[31],
    ]);
    let phoff = u64::from_le_bytes([
        bytes[32], bytes[33], bytes[34], bytes[35], bytes[36], bytes[37], bytes[38], bytes[39],
    ]);
    let phentsize = u16::from_le_bytes([bytes[54], bytes[55]]) as usize;
    let phnum = u16::from_le_bytes([bytes[56], bytes[57]]) as usize;
    if phentsize < 56 || phnum == 0 {
        return Err(AbantoKernelError::InvalidArgument);
    }

    let empty_seg = ElfLoadSegment {
        file_offset: 0,
        phys_addr: 0,
        file_size: 0,
        mem_size: 0,
        flags: 0,
    };
    let mut segments = [empty_seg; MAX_ELF_LOAD_SEGMENTS];
    let mut segment_count = 0usize;

    for idx in 0..phnum {
        let base = (phoff as usize)
            .checked_add(idx.checked_mul(phentsize).ok_or(AbantoKernelError::InvalidArgument)?)
            .ok_or(AbantoKernelError::InvalidArgument)?;
        let end = base.checked_add(56).ok_or(AbantoKernelError::InvalidArgument)?;
        if end > bytes.len() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let p_type = u32::from_le_bytes([
            bytes[base],
            bytes[base + 1],
            bytes[base + 2],
            bytes[base + 3],
        ]);
        if p_type != ELF_PT_LOAD {
            continue;
        }
        let p_flags = u32::from_le_bytes([
            bytes[base + 4],
            bytes[base + 5],
            bytes[base + 6],
            bytes[base + 7],
        ]);
        // Enforce strict W^X on every loaded ELF segment.
        if (p_flags & ELF_PF_W) != 0 && (p_flags & ELF_PF_X) != 0 {
            return Err(AbantoKernelError::CapabilityDenied);
        }
        let p_offset = u64::from_le_bytes([
            bytes[base + 8],
            bytes[base + 9],
            bytes[base + 10],
            bytes[base + 11],
            bytes[base + 12],
            bytes[base + 13],
            bytes[base + 14],
            bytes[base + 15],
        ]);
        let p_paddr = u64::from_le_bytes([
            bytes[base + 24],
            bytes[base + 25],
            bytes[base + 26],
            bytes[base + 27],
            bytes[base + 28],
            bytes[base + 29],
            bytes[base + 30],
            bytes[base + 31],
        ]);
        let p_filesz = u64::from_le_bytes([
            bytes[base + 32],
            bytes[base + 33],
            bytes[base + 34],
            bytes[base + 35],
            bytes[base + 36],
            bytes[base + 37],
            bytes[base + 38],
            bytes[base + 39],
        ]);
        let p_memsz = u64::from_le_bytes([
            bytes[base + 40],
            bytes[base + 41],
            bytes[base + 42],
            bytes[base + 43],
            bytes[base + 44],
            bytes[base + 45],
            bytes[base + 46],
            bytes[base + 47],
        ]);
        if p_memsz < p_filesz {
            return Err(AbantoKernelError::InvalidArgument);
        }
        let src_end = (p_offset as usize)
            .checked_add(p_filesz as usize)
            .ok_or(AbantoKernelError::InvalidArgument)?;
        if src_end > bytes.len() {
            return Err(AbantoKernelError::InvalidArgument);
        }
        if segment_count >= MAX_ELF_LOAD_SEGMENTS {
            return Err(AbantoKernelError::OutOfMemory);
        }
        segments[segment_count] = ElfLoadSegment {
            file_offset: p_offset,
            phys_addr: p_paddr,
            file_size: p_filesz,
            mem_size: p_memsz,
            flags: p_flags,
        };
        segment_count += 1;
    }

    if segment_count == 0 {
        return Err(AbantoKernelError::InvalidArgument);
    }

    let envelope = find_envelope8(bytes, expected_kind).ok_or(AbantoKernelError::NotFound)?;

    Ok(ParsedElf64Image {
        entry_addr,
        elf_machine,
        segment_count,
        segments,
        envelope,
    })
}

/// Scans an 8-byte-aligned ELF64 image buffer for the canonical 32-byte [`AbantoEnvelope8`].
pub fn find_envelope8(bytes: &[u8], expected_kind: AbantoArtifact8Kind) -> Option<AbantoEnvelope8> {
    if bytes.len() < 64 + ENVELOPE8_SIZE_BYTES {
        return None;
    }
    let magic = expected_kind.magic();
    let ver = ENVELOPE8_FORMAT_VERSION.to_le_bytes();
    let end = bytes.len() - ENVELOPE8_SIZE_BYTES;
    let mut off = 64usize;
    while off <= end {
        if bytes[off] == magic[0]
            && bytes[off + 1] == magic[1]
            && bytes[off + 2] == magic[2]
            && bytes[off + 3] == magic[3]
            && bytes[off + 4] == ver[0]
            && bytes[off + 5] == ver[1]
        {
            let mut raw = [0u8; ENVELOPE8_SIZE_BYTES];
            raw.copy_from_slice(&bytes[off..off + ENVELOPE8_SIZE_BYTES]);
            let env = AbantoEnvelope8::from_le_bytes(raw);
            let min_size = (env.seal_offset as u64).saturating_add(env.seal_bytes as u64);
            if env.validate(min_size).ok() == Some(expected_kind) {
                return Some(env);
            }
        }
        off += 8;
    }
    None
}

/// Validates a single universal `AUIR` (`target_arch = 0xFFFF`) container (including CRC-32)
/// and returns the zero-copy host-CPU slice (`NativeSlice` fast-path or `UniversalIr` section).
pub fn extract_auir_slice(container: &[u8], arch: AbantoArchId) -> Option<&[u8]> {
    match resolve_auir_section(container, arch as u16) {
        Ok((_, _, slice)) => Some(slice),
        Err(_) => None,
    }
}

/// Extracts an embedded ELF64 slice directly from a Polyglot `FATK+FATM` container
/// (`\BOOT\ABANTKRN.AKB` or fallback `\ABANTO\ABANTKRN.AKB`).
pub fn extract_fatm_elf(
    container: &[u8],
    arch: AbantoArchId,
    kind_magic: [u8; 4],
) -> Option<&[u8]> {
    if container.len() < 96 || container[0..4] != *b"FATK" {
        return None;
    }
    let ver = u16::from_le_bytes([container[4], container[5]]);
    let fatm_off = u64::from_le_bytes([
        container[12],
        container[13],
        container[14],
        container[15],
        container[16],
        container[17],
        container[18],
        container[19],
    ]) as usize;
    if ver != 1 || fatm_off.checked_add(32)? > container.len() {
        return None;
    }
    if container[fatm_off..fatm_off + 4] != *b"FATM" {
        return None;
    }
    let count = u16::from_le_bytes([container[fatm_off + 6], container[fatm_off + 7]]) as usize;
    let target_arch_id = arch as u16;
    for idx in 0..count {
        let e_off = fatm_off.checked_add(32)?.checked_add(idx.checked_mul(64)?)?;
        if e_off.checked_add(64)? > container.len() {
            return None;
        }
        let magic = &container[e_off..e_off + 4];
        let arch_id = u16::from_le_bytes([container[e_off + 4], container[e_off + 5]]);
        if magic == kind_magic && arch_id == target_arch_id {
            let off = u64::from_le_bytes([
                container[e_off + 8],
                container[e_off + 9],
                container[e_off + 10],
                container[e_off + 11],
                container[e_off + 12],
                container[e_off + 13],
                container[e_off + 14],
                container[e_off + 15],
            ]) as usize;
            let sz = u64::from_le_bytes([
                container[e_off + 16],
                container[e_off + 17],
                container[e_off + 18],
                container[e_off + 19],
                container[e_off + 20],
                container[e_off + 21],
                container[e_off + 22],
                container[e_off + 23],
            ]) as usize;
            let end = off.checked_add(sz)?;
            if end <= container.len() {
                return Some(&container[off..end]);
            }
            return None;
        }
    }
    None
}

/// Maps a raw UEFI memory descriptor type into the canonical [`AbantoMemoryKind`].
#[inline]
pub const fn map_uefi_memory_kind(uefi_type: u32) -> AbantoMemoryKind {
    match uefi_type {
        EFI_CONVENTIONAL_MEMORY | EFI_BOOT_SERVICES_CODE | EFI_BOOT_SERVICES_DATA => {
            AbantoMemoryKind::Usable
        }
        EFI_LOADER_CODE | EFI_LOADER_DATA | EFI_ACPI_RECLAIM_MEMORY => {
            AbantoMemoryKind::BootReclaimable
        }
        EFI_ACPI_MEMORY_NVS | EFI_MEMORY_MAPPED_IO | EFI_MEMORY_MAPPED_IO_PORT_SPACE => {
            AbantoMemoryKind::PlatformReserved
        }
        _ => AbantoMemoryKind::PlatformReserved,
    }
}

/// Normalizes a raw UEFI memory-map byte buffer into a compact, coalesced array of
/// [`AbantoMemoryRegion`] records (zero heap, single linear pass).
///
/// Returns the number of populated entries in `out`.
pub fn normalize_uefi_memory_map(
    raw_map: &[u8],
    desc_size: usize,
    out: &mut [AbantoMemoryRegion; MAX_BOOT_MEMORY_REGIONS],
) -> Result<usize, AbantoKernelError> {
    if desc_size < core::mem::size_of::<EfiMemoryDescriptor>() || raw_map.is_empty() {
        return Err(AbantoKernelError::InvalidArgument);
    }
    let count = raw_map.len() / desc_size;
    let mut written = 0usize;

    for idx in 0..count {
        let off = idx * desc_size;
        let mem_type = u32::from_le_bytes([
            raw_map[off],
            raw_map[off + 1],
            raw_map[off + 2],
            raw_map[off + 3],
        ]);
        let phys_start = u64::from_le_bytes([
            raw_map[off + 8],
            raw_map[off + 9],
            raw_map[off + 10],
            raw_map[off + 11],
            raw_map[off + 12],
            raw_map[off + 13],
            raw_map[off + 14],
            raw_map[off + 15],
        ]);
        let num_pages = u64::from_le_bytes([
            raw_map[off + 24],
            raw_map[off + 25],
            raw_map[off + 26],
            raw_map[off + 27],
            raw_map[off + 28],
            raw_map[off + 29],
            raw_map[off + 30],
            raw_map[off + 31],
        ]);
        let Some(byte_len) = num_pages.checked_mul(EFI_PAGE_SIZE) else {
            continue;
        };
        if byte_len == 0 {
            continue;
        }
        let kind = map_uefi_memory_kind(mem_type) as u32;

        // Coalesce contiguous compatible regions in-place to keep handoff compact and fast.
        if written > 0 {
            let prev = &mut out[written - 1];
            let prev_end = prev.phys_start.saturating_add(prev.byte_len);
            if prev.kind == kind && prev_end == phys_start {
                prev.byte_len = prev.byte_len.saturating_add(byte_len);
                continue;
            }
        }
        if written < MAX_BOOT_MEMORY_REGIONS {
            out[written] = AbantoMemoryRegion {
                phys_start,
                byte_len,
                kind,
                flags: 0,
            };
            written += 1;
        }
    }

    if written == 0 {
        return Err(AbantoKernelError::InvalidArgument);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use abanto_kernel_abi::{ABANTO_KERNEL_ABI_MINOR, ENV8_ARCH_ALL, ENV8_FLAG_HEADLESS_OK};

    fn make_desc_bytes(mem_type: u32, phys: u64, pages: u64) -> [u8; 48] {
        let mut d = [0u8; 48];
        d[0..4].copy_from_slice(&mem_type.to_le_bytes());
        d[8..16].copy_from_slice(&phys.to_le_bytes());
        d[24..32].copy_from_slice(&pages.to_le_bytes());
        d
    }

    #[test]
    fn normalizes_and_coalesces_uefi_memory_map() {
        let mut raw = [0u8; 144];
        raw[0..48].copy_from_slice(&make_desc_bytes(EFI_CONVENTIONAL_MEMORY, 0x1000_0000, 16));
        raw[48..96].copy_from_slice(&make_desc_bytes(EFI_BOOT_SERVICES_DATA, 0x1001_0000, 16));
        raw[96..144].copy_from_slice(&make_desc_bytes(EFI_MEMORY_MAPPED_IO, 0xFEC0_0000, 1));

        let empty = AbantoMemoryRegion {
            phys_start: 0,
            byte_len: 0,
            kind: 0,
            flags: 0,
        };
        let mut out = [empty; MAX_BOOT_MEMORY_REGIONS];
        let n = normalize_uefi_memory_map(&raw, 48, &mut out).expect("map ok");
        assert_eq!(n, 2);
        assert_eq!(out[0].phys_start, 0x1000_0000);
        assert_eq!(out[0].byte_len, 32 * 4096);
        assert_eq!(out[0].kind, AbantoMemoryKind::Usable as u32);
        assert_eq!(out[1].phys_start, 0xFEC0_0000);
        assert_eq!(out[1].kind, AbantoMemoryKind::PlatformReserved as u32);
    }

    #[test]
    fn validates_elf64_wx_segments_and_akb8_envelope() {
        let mut img = [0u8; 256];
        img[0..4].copy_from_slice(&[0x7F, b'E', b'L', b'F']);
        img[4] = 2;
        img[5] = 1;
        img[18..20].copy_from_slice(&ELF_MACHINE_X86_64.to_le_bytes());
        img[24..32].copy_from_slice(&0x0010_0000u64.to_le_bytes());
        img[32..40].copy_from_slice(&64u64.to_le_bytes());
        img[54..56].copy_from_slice(&56u16.to_le_bytes());
        img[56..58].copy_from_slice(&1u16.to_le_bytes());

        // PT_LOAD (R+X)
        img[64..68].copy_from_slice(&ELF_PT_LOAD.to_le_bytes());
        img[68..72].copy_from_slice(&(ELF_PF_R | ELF_PF_X).to_le_bytes());
        img[72..80].copy_from_slice(&128u64.to_le_bytes());
        img[88..96].copy_from_slice(&0x0010_0000u64.to_le_bytes());
        img[96..104].copy_from_slice(&64u64.to_le_bytes());
        img[104..112].copy_from_slice(&128u64.to_le_bytes());

        let env = AbantoEnvelope8::new(
            AbantoArtifact8Kind::KernelAkb8,
            ENV8_ARCH_ALL,
            ENV8_FLAG_HEADLESS_OK,
            ABANTO_KERNEL_ABI_MINOR,
            64,
            96,
            32,
        );
        img[128..160].copy_from_slice(&env.to_le_bytes());

        let parsed = inspect_elf64_image(&img, ELF_MACHINE_X86_64, AbantoArtifact8Kind::KernelAkb8)
            .expect("valid elf64");
        assert_eq!(parsed.entry_addr, 0x0010_0000);
        assert_eq!(parsed.segment_count, 1);
        assert_eq!(parsed.segments[0].phys_addr, 0x0010_0000);

        // Enforce strict W^X rejection.
        img[68..72].copy_from_slice(&(ELF_PF_R | ELF_PF_W | ELF_PF_X).to_le_bytes());
        assert_eq!(
            inspect_elf64_image(&img, ELF_MACHINE_X86_64, AbantoArtifact8Kind::KernelAkb8),
            Err(AbantoKernelError::CapabilityDenied)
        );
    }

    #[test]
    fn extracts_elf_from_polyglot_fatk_fatm_container() {
        let mut c = [0u8; 256];
        c[0..4].copy_from_slice(b"FATK");
        c[4..6].copy_from_slice(&1u16.to_le_bytes());
        c[12..20].copy_from_slice(&64u64.to_le_bytes());
        c[64..68].copy_from_slice(b"FATM");
        c[70..72].copy_from_slice(&1u16.to_le_bytes());
        // Entry 0 at 96: AKB8, arch_id=2 (AArch64), offset=192, size=8
        c[96..100].copy_from_slice(b"AKB8");
        c[100..102].copy_from_slice(&2u16.to_le_bytes());
        c[104..112].copy_from_slice(&192u64.to_le_bytes());
        c[112..120].copy_from_slice(&8u64.to_le_bytes());
        c[192..200].copy_from_slice(b"\x7fELF1234");

        let slice = extract_fatm_elf(&c, AbantoArchId::AArch64, *b"AKB8").expect("fatm hit");
        assert_eq!(slice, b"\x7fELF1234");
        assert_eq!(extract_fatm_elf(&c, AbantoArchId::X86_64, *b"AKB8"), None);
    }

    #[test]
    fn extracts_host_arch_slice_from_universal_auir_0xffff() {
        let mut buf = [0u8; 96];
        let payload = b"\x7fELFAUIR";
        let sec_off = 56u64;
        let total = 64u32;
        buf[0..4].copy_from_slice(&abanto_kernel_abi::AUIR_MAGIC);
        buf[4..6].copy_from_slice(&abanto_kernel_abi::AUIR_FORMAT_VERSION.to_le_bytes());
        buf[6..8].copy_from_slice(&abanto_kernel_abi::AUIR_TARGET_ARCH_UNIVERSAL.to_le_bytes());
        buf[8..10].copy_from_slice(&2u16.to_le_bytes());
        buf[12..16].copy_from_slice(&0x0001_0001u32.to_le_bytes());
        buf[16..20].copy_from_slice(&1u32.to_le_bytes());
        buf[24..28].copy_from_slice(&total.to_le_bytes());

        // NativeSlice entry for AArch64 (arch_id = 2, section_kind = 2)
        buf[32..34].copy_from_slice(&2u16.to_le_bytes());
        buf[34..36].copy_from_slice(&2u16.to_le_bytes());
        buf[40..48].copy_from_slice(&sec_off.to_le_bytes());
        buf[48..56].copy_from_slice(&(payload.len() as u64).to_le_bytes());
        buf[56..64].copy_from_slice(payload);
        let crc = abanto_kernel_abi::auir_crc32_with_zeroed_field(&buf[..total as usize]);
        buf[28..32].copy_from_slice(&crc.to_le_bytes());

        assert_eq!(extract_auir_slice(&buf, AbantoArchId::AArch64), Some(&payload[..]));
        assert_eq!(extract_auir_slice(&buf, AbantoArchId::X86_64), None);

        let mut bad = buf;
        bad[58] ^= 0xFF;
        assert_eq!(extract_auir_slice(&bad, AbantoArchId::AArch64), None);
    }
}
