// SPDX-License-Identifier: Apache-2.0 OR MIT
// Project: ABANTO-KERNEL (AK) V9.0
// Binary: BOOTX64.EFI (`x86_64-unknown-uefi`) / BOOTAA64.EFI (`aarch64-unknown-uefi`)
// Environment: #![no_std], zero heap, zero external crates, fast direct-boot path

//! Freestanding fast-boot UEFI application for `ABANTO-KERNEL v9.0`.
//!
//! Fast-boot diagram flow:
//! ```text
//! UEFI Firmware (OVMF / Real PC / ARM64)
//!   -> efi_main(image_handle, system_table)
//!   -> 1. Disable watchdog + probe GOP framebuffer (single call, no mode loops)
//!   -> 2. Open boot volume (LoadedImage -> SimpleFileSystem)
//!   -> 3. Direct read \ABANTO\<X64|AA64>\{KERNEL.AKB, OS.AOS, GUI.AUI, APP.AEP}
//!         (fallback: \ABANTO\ABANTKRN.AKB Polyglot FATK+FATM container)
//!   -> 4. Validate ELF64 W^X PT_LOAD segments + 32-byte AKB8/AOS8/AUI8/AEP8 envelopes
//!   -> 5. Capture ACPI RSDP / FDT from ConfigurationTable (single pass)
//!   -> 6. Single-pass GetMemoryMap -> normalize -> prepare_boot_plan (64B desc + 32B ABBT)
//!   -> 7. ExitBootServices (single retry max)
//!   -> 8. Direct architecture jump (cli/DAIF mask, higher-half CR3 or clean MMU drop, e_entry)
//! ```

#![no_std]
#![cfg_attr(target_os = "uefi", no_main)]

#[cfg(target_os = "uefi")]
mod uefi_entry {
    use core::ffi::c_void;
    use core::mem::size_of;
    use core::ptr;

    use abanto_boot_manager::uefi::{
        extract_fatm_elf, inspect_elf64_image, normalize_uefi_memory_map, EfiBootServices,
        EfiFileProtocol, EfiGraphicsOutputProtocol, EfiGuid, EfiLoadedImageProtocol,
        EfiMemoryDescriptor, EfiSimpleFileSystemProtocol, EfiSystemTable, ParsedElf64Image,
        UefiArchSlots, EFI_ACPI_20_TABLE_GUID, EFI_ALLOCATE_ADDRESS, EFI_ALLOCATE_ANY_PAGES,
        EFI_ALLOCATE_MAX_ADDRESS, EFI_BUFFER_TOO_SMALL, EFI_DTB_TABLE_GUID, EFI_FILE_MODE_READ,
        EFI_GRAPHICS_OUTPUT_PROTOCOL_GUID, EFI_LOADER_CODE, EFI_LOADER_DATA,
        EFI_LOADED_IMAGE_PROTOCOL_GUID, EFI_PAGE_SIZE, EFI_SIMPLE_FILE_SYSTEM_PROTOCOL_GUID,
        EFI_SUCCESS,
    };
    use abanto_boot_manager::{
        prepare_boot_plan, AbbtHandoff, EarlyBootRequest, FirmwareProtocol,
        MAX_BOOT_MEMORY_REGIONS,
    };
    use abanto_kernel_abi::{
        AbantoArtifact8Kind, AbantoBootDescriptor, AbantoBootMode, AbantoMemoryRegion,
    };

    #[cfg(target_arch = "x86_64")]
    const ACTIVE_SLOTS: UefiArchSlots = abanto_boot_manager::uefi::X86_64_UEFI_SLOTS;
    #[cfg(target_arch = "aarch64")]
    const ACTIVE_SLOTS: UefiArchSlots = abanto_boot_manager::uefi::AARCH64_UEFI_SLOTS;

    /// Max bytes read per boot binary (4 MiB slot ceiling matches `HW_SLOTS` spacing).
    const MAX_BINARY_BYTES: usize = 4 * 1024 * 1024;
    /// Max bytes read for fallback Polyglot container (`ABANTKRN.AKB`).
    const MAX_CONTAINER_BYTES: usize = 4 * 1024 * 1024;
    /// Static scratch buffer size for raw UEFI memory map (16 KiB).
    const RAW_MMAP_CAP: usize = 16 * 1024;

    /// Fixed-size NUL-terminated UTF-16LE literal builder (zero heap).
    const fn utf16<const N: usize>(s: &str) -> [u16; N] {
        let bytes = s.as_bytes();
        let mut out = [0u16; N];
        let mut i = 0usize;
        while i < bytes.len() && i + 1 < N {
            out[i] = bytes[i] as u16;
            i += 1;
        }
        out
    }

    // Exact FAT32 8.3 paths matching `build_universal_image.py` (no slow LFN scanning needed).
    #[cfg(target_arch = "x86_64")]
    const PATH_KERNEL: [u16; 23] = utf16("\\ABANTO\\X64\\KERNEL.AKB");
    #[cfg(target_arch = "x86_64")]
    const PATH_OS: [u16; 19] = utf16("\\ABANTO\\X64\\OS.AOS");
    #[cfg(target_arch = "x86_64")]
    const PATH_GUI: [u16; 20] = utf16("\\ABANTO\\X64\\GUI.AUI");
    #[cfg(target_arch = "x86_64")]
    const PATH_APP: [u16; 20] = utf16("\\ABANTO\\X64\\APP.AEP");

    #[cfg(target_arch = "aarch64")]
    const PATH_KERNEL: [u16; 24] = utf16("\\ABANTO\\AA64\\KERNEL.AKB");
    #[cfg(target_arch = "aarch64")]
    const PATH_OS: [u16; 20] = utf16("\\ABANTO\\AA64\\OS.AOS");
    #[cfg(target_arch = "aarch64")]
    const PATH_GUI: [u16; 21] = utf16("\\ABANTO\\AA64\\GUI.AUI");
    #[cfg(target_arch = "aarch64")]
    const PATH_APP: [u16; 21] = utf16("\\ABANTO\\AA64\\APP.AEP");

    const PATH_CONTAINER: [u16; 21] = utf16("\\ABANTO\\ABANTKRN.AKB");

    const MSG_BANNER: [u16; 31] = utf16("[ABANTO-UEFI] v9.0 fast-boot\r\n");
    const MSG_ERR_FS: [u16; 25] = utf16("[ABANTO-UEFI] FS error\r\n");
    const MSG_ERR_KERNEL: [u16; 31] = utf16("[ABANTO-UEFI] kernel invalid\r\n");
    const MSG_ERR_EXIT: [u16; 33] = utf16("[ABANTO-UEFI] ExitBootServices\r\n");
    const MSG_JUMP: [u16; 31] = utf16("[ABANTO-UEFI] jumping kernel\r\n");

    /// Writes a UTF-16LE status line to UEFI `ConOut` if present.
    fn con_print(st: *const EfiSystemTable, msg: &[u16]) {
        // SAFETY: Valid UEFI system table pointer provided by firmware prior to ExitBootServices.
        let con_out = unsafe { (*st).con_out };
        if !con_out.is_null() {
            // SAFETY: Non-null ConOut protocol pointer and NUL-terminated static UTF-16 buffer.
            let _ = unsafe { ((*con_out).output_string)(con_out, msg.as_ptr()) };
        }
    }

    /// Allocates `bytes` rounded up to 4 KiB pages at `fixed_addr` if `Some`, or any address if `None`.
    fn alloc_pages_buf(
        bs: *const EfiBootServices,
        bytes: usize,
        mem_type: u32,
        fixed_addr: Option<u64>,
        max_addr: Option<u64>,
    ) -> Option<u64> {
        let pages = bytes.div_ceil(EFI_PAGE_SIZE as usize);
        let (alloc_type, mut addr) = match (fixed_addr, max_addr) {
            (Some(a), _) => (EFI_ALLOCATE_ADDRESS, a),
            (None, Some(m)) => (EFI_ALLOCATE_MAX_ADDRESS, m),
            (None, None) => (EFI_ALLOCATE_ANY_PAGES, 0),
        };
        // SAFETY: UEFI BootServices table is valid prior to ExitBootServices.
        let status = unsafe { ((*bs).allocate_pages)(alloc_type, mem_type, pages, &mut addr) };
        if status == EFI_SUCCESS {
            Some(addr)
        } else {
            None
        }
    }

    /// Reads an open file sequentially into `dst_addr` (up to `max_bytes`), returning bytes read.
    fn read_file_into(
        root: *mut EfiFileProtocol,
        path: &[u16],
        dst_addr: u64,
        max_bytes: usize,
    ) -> Option<usize> {
        let mut handle: *mut EfiFileProtocol = ptr::null_mut();
        // SAFETY: Valid root directory handle and NUL-terminated UTF-16 path.
        let st = unsafe { ((*root).open)(root, &mut handle, path.as_ptr(), EFI_FILE_MODE_READ, 0) };
        if st != EFI_SUCCESS || handle.is_null() {
            return None;
        }
        let mut total = 0usize;
        while total < max_bytes {
            let mut chunk = max_bytes - total;
            let dst = (dst_addr as usize + total) as *mut c_void;
            // SAFETY: Caller reserved `max_bytes` writable pages at `dst_addr`.
            let rst = unsafe { ((*handle).read)(handle, &mut chunk, dst) };
            if rst != EFI_SUCCESS {
                // SAFETY: Valid open file handle.
                let _ = unsafe { ((*handle).close)(handle) };
                return None;
            }
            if chunk == 0 {
                break;
            }
            total += chunk;
        }
        // SAFETY: Valid open file handle.
        let _ = unsafe { ((*handle).close)(handle) };
        if total > 0 {
            Some(total)
        } else {
            None
        }
    }

    /// Locates an ACPI 2.0 RSDP (preferred on x86_64) or Flattened Device Tree (preferred on AArch64).
    fn find_platform_table(st: *const EfiSystemTable) -> u64 {
        // SAFETY: Valid UEFI system table pointer prior to ExitBootServices.
        let (count, ptr_tbl) = unsafe { ((*st).number_of_table_entries, (*st).configuration_table) };
        if ptr_tbl.is_null() || count == 0 {
            return 0;
        }
        let mut acpi_phys = 0u64;
        let mut dtb_phys = 0u64;
        for i in 0..count {
            // SAFETY: Bounded by firmware-reported `number_of_table_entries`.
            let entry = unsafe { *ptr_tbl.add(i) };
            if entry.vendor_guid == EFI_ACPI_20_TABLE_GUID && acpi_phys == 0 {
                acpi_phys = entry.vendor_table as u64;
            } else if entry.vendor_guid == EFI_DTB_TABLE_GUID && dtb_phys == 0 {
                dtb_phys = entry.vendor_table as u64;
            }
        }
        #[cfg(target_arch = "aarch64")]
        {
            if dtb_phys != 0 {
                dtb_phys
            } else {
                acpi_phys
            }
        }
        #[cfg(target_arch = "x86_64")]
        {
            if acpi_phys != 0 {
                acpi_phys
            } else {
                dtb_phys
            }
        }
    }

    /// Probes GOP linear framebuffer in a single non-blocking `LocateProtocol` call.
    fn probe_gop(bs: *const EfiBootServices) -> (u64, u64) {
        let mut gop_ptr: *mut c_void = ptr::null_mut();
        let guid: EfiGuid = EFI_GRAPHICS_OUTPUT_PROTOCOL_GUID;
        // SAFETY: Valid UEFI BootServices pointer prior to ExitBootServices.
        let status = unsafe { ((*bs).locate_protocol)(&guid, ptr::null_mut(), &mut gop_ptr) };
        if status != EFI_SUCCESS || gop_ptr.is_null() {
            return (0, 0);
        }
        let gop = gop_ptr as *const EfiGraphicsOutputProtocol;
        // SAFETY: Valid GOP protocol returned by firmware.
        let mode = unsafe { (*gop).mode };
        if mode.is_null() {
            return (0, 0);
        }
        // SAFETY: Valid GOP mode pointer; check `info` before dereferencing.
        let (base, info) = unsafe { ((*mode).frame_buffer_base, (*mode).info) };
        if base == 0 || info.is_null() {
            return (0, 0);
        }
        // SAFETY: Valid GOP mode information struct.
        let (w, h) = unsafe { ((*info).horizontal_resolution, (*info).vertical_resolution) };
        if w == 0 || h == 0 {
            return (0, 0);
        }
        (base, ((w as u64) << 32) | (h as u64))
    }

    /// Cleans and invalidates D-cache lines for `[start, start + len)` on AArch64 so
    /// code and handoff data remain coherent after disabling the EL1 MMU/D-cache.
    #[cfg(target_arch = "aarch64")]
    unsafe fn aarch64_clean_dcache(start: u64, len: usize) {
        let mut addr = start & !63u64;
        let end = start.saturating_add(len as u64);
        while addr < end {
            // SAFETY: Valid writable physical memory range populated by loader post-EBS.
            unsafe {
                core::arch::asm!("dc civac, {addr}", addr = in(reg) addr, options(nostack, preserves_flags));
            }
            addr = addr.saturating_add(64);
        }
    }

    /// Fast overlap-safe 64-bit word transfer used strictly inside the pre-kernel UEFI loader.
    ///
    /// # Safety
    /// Caller must hold exclusive access to `[dst, dst + len)` and valid readable `[src, src + len)`.
    unsafe fn transfer_bytes(src: *const u8, dst: *mut u8, len: usize) {
        if len == 0 || src as *mut u8 == dst {
            return;
        }
        // Handle overlapping upward shifts safely by transferring backward.
        if (dst as usize) > (src as usize) && (dst as usize) < (src as usize).saturating_add(len) {
            let mut i = len;
            while i > 0 {
                i -= 1;
                // SAFETY: Caller guarantees exclusive valid source and destination ranges.
                unsafe {
                    ptr::write_volatile(dst.add(i), ptr::read_volatile(src.add(i)));
                }
            }
            return;
        }
        let mut off = 0usize;
        while off + 8 <= len {
            // SAFETY: Unaligned 64-bit transfer within validated `[src, src+len)` and `[dst, dst+len)`.
            unsafe {
                let word = ptr::read_unaligned(src.add(off) as *const u64);
                ptr::write_unaligned(dst.add(off) as *mut u64, word);
            }
            off += 8;
        }
        while off < len {
            // SAFETY: Trailing byte transfer within validated ranges.
            unsafe {
                ptr::write_volatile(dst.add(off), ptr::read_volatile(src.add(off)));
            }
            off += 1;
        }
    }

    /// Copies validated `PT_LOAD` segments from `raw_kernel_addr` to their physical destinations.
    ///
    /// # Safety
    /// Caller must hold exclusive physical ownership of target segment ranges (post-ExitBootServices).
    unsafe fn load_kernel_segments(raw_kernel_addr: u64, parsed: &ParsedElf64Image) {
        for idx in 0..parsed.segment_count {
            let seg = parsed.segments[idx];
            let src = (raw_kernel_addr + seg.file_offset) as *const u8;
            let dst = seg.phys_addr as *mut u8;
            if seg.file_size > 0 && dst != src as *mut u8 {
                // SAFETY: Segment bounds validated by `inspect_elf64_image`; exclusive ownership post-EBS.
                unsafe {
                    transfer_bytes(src, dst, seg.file_size as usize);
                }
            }
            if seg.mem_size > seg.file_size {
                let bss_len = (seg.mem_size - seg.file_size) as usize;
                // SAFETY: Tail BSS slice inside validated `p_memsz` range.
                unsafe {
                    ptr::write_bytes(dst.add(seg.file_size as usize), 0, bss_len);
                }
            }
            #[cfg(target_arch = "aarch64")]
            // SAFETY: Flush written segment bytes to RAM prior to dropping MMU/D-cache.
            unsafe {
                aarch64_clean_dcache(seg.phys_addr, seg.mem_size as usize);
            }
        }
    }

    /// Builds a 4-page higher-half + identity page table (0..1 GiB via 2 MiB pages) and jumps
    /// through a low-memory trampoline so `BOOTX64.EFI` works even on >4 GiB RAM machines.
    #[cfg(target_arch = "x86_64")]
    unsafe fn arch_handoff_jump(
        low_page: u64,
        pt_base: u64,
        entry_addr: u64,
        desc_phys: u64,
        abbt_phys: u64,
    ) -> ! {
        // SAFETY: Caller masked interrupts after ExitBootServices and reserved 4 zeroed 4 KiB pages.
        unsafe {
            ptr::write_bytes(pt_base as *mut u8, 0, 4 * (EFI_PAGE_SIZE as usize));
            let pml4 = pt_base as *mut u64;
            let pdpt_low = (pt_base + 0x1000) as *mut u64;
            let pdpt_high = (pt_base + 0x2000) as *mut u64;
            let pd = (pt_base + 0x3000) as *mut u64;

            // PML4[0] -> PDPT_LOW, PML4[511] -> PDPT_HIGH
            ptr::write_volatile(pml4, (pt_base + 0x1000) | 0x3);
            ptr::write_volatile(pml4.add(511), (pt_base + 0x2000) | 0x3);
            // PDPT_LOW[0] -> PD, PDPT_HIGH[510] -> PD (0xFFFF_FFFF_8000_0000..)
            ptr::write_volatile(pdpt_low, (pt_base + 0x3000) | 0x3);
            ptr::write_volatile(pdpt_high.add(510), (pt_base + 0x3000) | 0x3);

            // Map 512 x 2 MiB pages (0..1 GiB) with Present | Writable | PageSize (0x83).
            for i in 0..512u64 {
                ptr::write_volatile(pd.add(i as usize), (i << 21) | 0x83);
            }

            // Place 6-byte trampoline in executable low_page+2048: `mov cr3, rax; jmp rbx; hlt`
            let tramp_addr = low_page + 2048;
            let tramp_code: [u8; 6] = [0x0F, 0x22, 0xD8, 0xFF, 0xE3, 0xF4];
            transfer_bytes(tramp_code.as_ptr(), tramp_addr as *mut u8, tramp_code.len());

            core::arch::asm!(
                "cli",
                "cld",
                "jmp {tramp}",
                tramp = in(reg) tramp_addr,
                in("rax") pt_base,
                in("rbx") entry_addr,
                in("rdi") desc_phys,
                in("rsi") abbt_phys,
                options(noreturn),
            );
        }
    }

    /// Masks DAIF, flushes handoff/caches, disables EL1 MMU/D-cache cleanly if enabled, and
    /// branches into `abanto_kernel_entry(desc_phys, abbt_phys)` (`X0`, `X1`).
    #[cfg(target_arch = "aarch64")]
    unsafe fn arch_handoff_jump(
        low_page: u64,
        _pt_base: u64,
        entry_addr: u64,
        desc_phys: u64,
        abbt_phys: u64,
    ) -> ! {
        // SAFETY: Post-ExitBootServices exclusive CPU handoff into loaded AArch64 kernel entry.
        unsafe {
            aarch64_clean_dcache(low_page, EFI_PAGE_SIZE as usize);
            core::arch::asm!(
                "msr daifset, #0xF",
                "dsb sy",
                "mrs {sctlr}, sctlr_el1",
                "bic {sctlr}, {sctlr}, #0x5", // clear M (bit 0) and C (bit 2)
                "bic {sctlr}, {sctlr}, #0x1000", // clear I (bit 12)
                "msr sctlr_el1, {sctlr}",
                "ic iallu",
                "dsb sy",
                "isb",
                "mov x0, {desc}",
                "mov x1, {abbt}",
                "br {entry}",
                sctlr = out(reg) _,
                desc = in(reg) desc_phys,
                abbt = in(reg) abbt_phys,
                entry = in(reg) entry_addr,
                options(noreturn),
            );
        }
    }

    fn halt_forever() -> ! {
        loop {
            core::hint::spin_loop();
        }
    }

    #[allow(unreachable_pub)]
    #[no_mangle]
    pub extern "efiapi" fn efi_main(image_handle: *mut c_void, st: *mut EfiSystemTable) -> usize {
        if st.is_null() {
            return EFI_BUFFER_TOO_SMALL;
        }
        // SAFETY: Firmware guarantees valid SystemTable and BootServices pointers at efi_main.
        let bs = unsafe { (*st).boot_services };
        if bs.is_null() {
            return EFI_BUFFER_TOO_SMALL;
        }

        // Disable firmware watchdog immediately for uninterrupted fast boot.
        // SAFETY: Standard UEFI SetWatchdogTimer(0, 0, 0, null) call.
        let _ = unsafe { ((*bs).set_watchdog_timer)(0, 0, 0, ptr::null()) };
        con_print(st, &MSG_BANNER);

        // 1. Non-blocking GOP framebuffer probe.
        let (fb_phys, fb_dims) = probe_gop(bs);
        let platform_table_phys = find_platform_table(st);

        // 2. Acquire boot volume SimpleFileSystem via LoadedImage.
        let mut li_ptr: *mut c_void = ptr::null_mut();
        let li_guid = EFI_LOADED_IMAGE_PROTOCOL_GUID;
        // SAFETY: Valid image handle and GUID.
        if unsafe { ((*bs).handle_protocol)(image_handle, &li_guid, &mut li_ptr) } != EFI_SUCCESS
            || li_ptr.is_null()
        {
            con_print(st, &MSG_ERR_FS);
            return EFI_BUFFER_TOO_SMALL;
        }
        // SAFETY: Valid LoadedImage protocol interface.
        let dev_handle = unsafe { (*(li_ptr as *const EfiLoadedImageProtocol)).device_handle };
        let mut fs_ptr: *mut c_void = ptr::null_mut();
        let fs_guid = EFI_SIMPLE_FILE_SYSTEM_PROTOCOL_GUID;
        // SAFETY: Valid boot device handle.
        if unsafe { ((*bs).handle_protocol)(dev_handle, &fs_guid, &mut fs_ptr) } != EFI_SUCCESS
            || fs_ptr.is_null()
        {
            con_print(st, &MSG_ERR_FS);
            return EFI_BUFFER_TOO_SMALL;
        }
        let mut root: *mut EfiFileProtocol = ptr::null_mut();
        // SAFETY: Valid SimpleFileSystem protocol.
        if unsafe {
            ((*(fs_ptr as *mut EfiSimpleFileSystemProtocol)).open_volume)(
                fs_ptr as *mut EfiSimpleFileSystemProtocol,
                &mut root,
            )
        } != EFI_SUCCESS
            || root.is_null()
        {
            con_print(st, &MSG_ERR_FS);
            return EFI_BUFFER_TOO_SMALL;
        }

        // 3. Allocate fast-path staging buffers (kernel + fixed Ring-3 slots matching HW_SLOTS).
        let Some(raw_kernel_addr) =
            alloc_pages_buf(bs, MAX_BINARY_BYTES, EFI_LOADER_DATA, None, None)
        else {
            con_print(st, &MSG_ERR_KERNEL);
            return EFI_BUFFER_TOO_SMALL;
        };
        let aos_slot = alloc_pages_buf(
            bs,
            MAX_BINARY_BYTES,
            EFI_LOADER_DATA,
            Some(ACTIVE_SLOTS.aos_slot_phys),
            None,
        )
        .unwrap_or(ACTIVE_SLOTS.aos_slot_phys);
        let aui_slot = alloc_pages_buf(
            bs,
            MAX_BINARY_BYTES,
            EFI_LOADER_DATA,
            Some(ACTIVE_SLOTS.aui_slot_phys),
            None,
        )
        .unwrap_or(ACTIVE_SLOTS.aui_slot_phys);
        let aep_slot = alloc_pages_buf(
            bs,
            MAX_BINARY_BYTES,
            EFI_LOADER_DATA,
            Some(ACTIVE_SLOTS.aep_slot_phys),
            None,
        )
        .unwrap_or(ACTIVE_SLOTS.aep_slot_phys);

        // Read 8.3 arch binaries directly into target slots (fastest path, zero extra memcpy).
        let mut kernel_len = read_file_into(root, &PATH_KERNEL, raw_kernel_addr, MAX_BINARY_BYTES);
        let mut os_present = read_file_into(root, &PATH_OS, aos_slot, MAX_BINARY_BYTES).is_some();
        let mut gui_present = read_file_into(root, &PATH_GUI, aui_slot, MAX_BINARY_BYTES).is_some();
        let mut app_present = read_file_into(root, &PATH_APP, aep_slot, MAX_BINARY_BYTES).is_some();

        // Fallback: load single Polyglot FATK+FATM container `\ABANTO\ABANTKRN.AKB`.
        if kernel_len.is_none() {
            if let Some(c_addr) =
                alloc_pages_buf(bs, MAX_CONTAINER_BYTES, EFI_LOADER_DATA, None, None)
            {
                if let Some(c_len) =
                    read_file_into(root, &PATH_CONTAINER, c_addr, MAX_CONTAINER_BYTES)
                {
                    // SAFETY: Newly read container buffer valid for `c_len` bytes.
                    let container =
                        unsafe { core::slice::from_raw_parts(c_addr as *const u8, c_len) };
                    if let Some(k_slice) = extract_fatm_elf(container, ACTIVE_SLOTS.arch, *b"AKB8")
                    {
                        // SAFETY: Transfers extracted kernel ELF into staging buffer.
                        unsafe {
                            transfer_bytes(
                                k_slice.as_ptr(),
                                raw_kernel_addr as *mut u8,
                                k_slice.len(),
                            );
                        }
                        kernel_len = Some(k_slice.len());
                    }
                    if !os_present {
                        if let Some(o_slice) =
                            extract_fatm_elf(container, ACTIVE_SLOTS.arch, *b"AOS8")
                        {
                            // SAFETY: Transfers extracted OS ELF into fixed slot.
                            unsafe {
                                transfer_bytes(
                                    o_slice.as_ptr(),
                                    aos_slot as *mut u8,
                                    o_slice.len(),
                                );
                            }
                            os_present = true;
                        }
                    }
                    if !gui_present {
                        if let Some(g_slice) =
                            extract_fatm_elf(container, ACTIVE_SLOTS.arch, *b"AUI8")
                        {
                            // SAFETY: Transfers extracted GUI ELF into fixed slot.
                            unsafe {
                                transfer_bytes(
                                    g_slice.as_ptr(),
                                    aui_slot as *mut u8,
                                    g_slice.len(),
                                );
                            }
                            gui_present = true;
                        }
                    }
                    if !app_present {
                        if let Some(a_slice) =
                            extract_fatm_elf(container, ACTIVE_SLOTS.arch, *b"AEP8")
                        {
                            // SAFETY: Transfers extracted app ELF into fixed slot.
                            unsafe {
                                transfer_bytes(
                                    a_slice.as_ptr(),
                                    aep_slot as *mut u8,
                                    a_slice.len(),
                                );
                            }
                            app_present = true;
                        }
                    }
                }
            }
        }
        // SAFETY: Done reading boot files prior to ExitBootServices.
        let _ = unsafe { ((*root).close)(root) };

        let Some(k_bytes_len) = kernel_len else {
            con_print(st, &MSG_ERR_KERNEL);
            return EFI_BUFFER_TOO_SMALL;
        };

        // 4. Validate ELF64 W^X segments + canonical 32-byte AKB8 envelope.
        // SAFETY: Valid buffer populated with `k_bytes_len` bytes.
        let k_slice =
            unsafe { core::slice::from_raw_parts(raw_kernel_addr as *const u8, k_bytes_len) };
        let Ok(parsed_kernel) =
            inspect_elf64_image(k_slice, ACTIVE_SLOTS.elf_machine, AbantoArtifact8Kind::KernelAkb8)
        else {
            con_print(st, &MSG_ERR_KERNEL);
            return EFI_BUFFER_TOO_SMALL;
        };

        // Select boot mode automatically from loaded artifacts + GOP state.
        let boot_mode = if gui_present && !os_present && fb_phys != 0 && fb_dims != 0 {
            AbantoBootMode::DirectGuiMode
        } else if gui_present && os_present && fb_phys != 0 && fb_dims != 0 {
            AbantoBootMode::GuiMode
        } else if os_present {
            AbantoBootMode::HeadlessMode
        } else {
            AbantoBootMode::MinimalKernel
        };
        let _ = app_present;

        // 5. Allocate low-memory handoff page (desc + abbt + mmap + x86_64 trampoline) + 4 PT pages.
        let Some(low_page) = alloc_pages_buf(
            bs,
            EFI_PAGE_SIZE as usize,
            EFI_LOADER_CODE,
            None,
            Some(ACTIVE_SLOTS.low_alloc_max_phys),
        ) else {
            con_print(st, &MSG_ERR_KERNEL);
            return EFI_BUFFER_TOO_SMALL;
        };
        let Some(pt_base) = alloc_pages_buf(
            bs,
            4 * (EFI_PAGE_SIZE as usize),
            EFI_LOADER_DATA,
            None,
            Some(ACTIVE_SLOTS.low_alloc_max_phys),
        ) else {
            con_print(st, &MSG_ERR_KERNEL);
            return EFI_BUFFER_TOO_SMALL;
        };
        let Some(raw_mmap_addr) = alloc_pages_buf(bs, RAW_MMAP_CAP, EFI_LOADER_DATA, None, None)
        else {
            con_print(st, &MSG_ERR_EXIT);
            return EFI_BUFFER_TOO_SMALL;
        };

        con_print(st, &MSG_JUMP);

        // 6. Single-pass GetMemoryMap + ExitBootServices (1 fast retry if map_key races).
        let desc_phys = low_page;
        let abbt_phys = low_page + 64;
        let mmap_phys = low_page + 128;

        let empty_region = AbantoMemoryRegion {
            phys_start: 0,
            byte_len: 0,
            kind: 0,
            flags: 0,
        };
        let mut normalized = [empty_region; MAX_BOOT_MEMORY_REGIONS];

        let mut exited = false;
        let mut map_desc_count = 0usize;
        for _attempt in 0..2 {
            let mut map_size = RAW_MMAP_CAP;
            let mut map_key = 0usize;
            let mut desc_size = size_of::<EfiMemoryDescriptor>();
            let mut desc_ver = 0u32;
            // SAFETY: Valid raw_mmap_addr buffer with `RAW_MMAP_CAP` bytes reserved.
            let gm_status = unsafe {
                ((*bs).get_memory_map)(
                    &mut map_size,
                    raw_mmap_addr as *mut EfiMemoryDescriptor,
                    &mut map_key,
                    &mut desc_size,
                    &mut desc_ver,
                )
            };
            if gm_status != EFI_SUCCESS {
                continue;
            }
            // SAFETY: Firmware populated `map_size` bytes in `raw_mmap_addr`.
            let raw_slice =
                unsafe { core::slice::from_raw_parts(raw_mmap_addr as *const u8, map_size) };
            let Ok(n) = normalize_uefi_memory_map(raw_slice, desc_size, &mut normalized) else {
                continue;
            };
            map_desc_count = n;
            // SAFETY: Immediately exits UEFI boot services with exact returned `map_key`.
            if unsafe { ((*bs).exit_boot_services)(image_handle, map_key) } == EFI_SUCCESS {
                exited = true;
                break;
            }
        }
        if !exited || map_desc_count == 0 {
            con_print(st, &MSG_ERR_EXIT);
            return EFI_BUFFER_TOO_SMALL;
        }

        // 7. Build canonical 64B AbantoBootDescriptor + 32B ABBT handoff (pure #![no_std], zero alloc).
        let req = EarlyBootRequest {
            arch: ACTIVE_SLOTS.arch,
            firmware: FirmwareProtocol::Uefi,
            boot_mode,
            memory_map_phys: mmap_phys,
            logical_cpu_hint: 1,
            platform_table_phys,
            framebuffer_phys: fb_phys,
            framebuffer_dims: fb_dims,
            irq_controller_phys: ACTIVE_SLOTS.irq_primary_phys,
            irq_secondary_phys: ACTIVE_SLOTS.irq_secondary_phys,
            max_irq_lines: 256,
            interrupts_masked_on_entry: true,
            kernel_envelope: parsed_kernel.envelope,
            kernel_image_bytes: k_bytes_len as u64,
        };
        let Ok(plan) = prepare_boot_plan(&req, &normalized[..map_desc_count]) else {
            halt_forever();
        };

        // SAFETY: Exclusive access to low handoff page post-ExitBootServices.
        unsafe {
            ptr::write(desc_phys as *mut AbantoBootDescriptor, plan.descriptor);
            ptr::write(abbt_phys as *mut AbbtHandoff, plan.abbt);
            transfer_bytes(
                normalized.as_ptr() as *const u8,
                mmap_phys as *mut u8,
                map_desc_count * size_of::<AbantoMemoryRegion>(),
            );
            #[cfg(target_arch = "aarch64")]
            {
                aarch64_clean_dcache(aos_slot, MAX_BINARY_BYTES);
                aarch64_clean_dcache(aui_slot, MAX_BINARY_BYTES);
                aarch64_clean_dcache(aep_slot, MAX_BINARY_BYTES);
            }
            load_kernel_segments(raw_kernel_addr, &parsed_kernel);
            arch_handoff_jump(low_page, pt_base, parsed_kernel.entry_addr, desc_phys, abbt_phys);
        }
    }

    #[panic_handler]
    fn panic(_info: &core::panic::PanicInfo) -> ! {
        halt_forever()
    }
}

#[cfg(not(target_os = "uefi"))]
fn main() {}
