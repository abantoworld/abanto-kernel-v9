#!/usr/bin/env python3
"""ABANTO-KERNEL (AK) v9.0 — Single Universal File-per-Layer Image Builder.

Produces strictly ONE universal file per layer (zero duplicate arch dirs, zero scattered drivers):
  1. `abanto-kernel.akb` (Pure Ring-0 `FATK` container at `/BOOT/ABANTKRN.AKB` + Partition 2):
     embeds ONLY x86_64, AArch64, and RISC-V 64 kernel ELFs (0 OS, 0 GUI, 0 apps, 0 drivers).
  2. `abanto-os.aos` (`AUIR 0xFFFF` at `/ABANTO/OS.AOS`).
  3. `asutra-gui.aui` (`AUIR 0xFFFF` at `/ABANTO/GUI.AUI`, direct Mode 4 bootable).
  4. `abanto-drivers.adm` (Unified `AUIR 0xFFFF` driver bundle at `/ABANTO/DRIVERS.ADM`):
     contains all 8 isolated Ring-3 classes (NVMe/VirtIO-blk, USB xHCI/HID, GPU/GOP/VirtIO-GPU,
     Network/e1000e/VirtIO-Net/Wi-Fi, Audio/HDA, Input, ACPI/Power, AFS-ULTIMA FS).
  5. `hello-world.aep` (`AUIR 0xFFFF` universal app at `/ABANTO/APP.AEP`).
  6. `dist/abanto-universal.img` (GPT + FAT32 ESP >= 65,525 clusters + Partition 2 pure `FATK`).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import struct
import uuid
import zlib
from pathlib import Path

SECTOR_SIZE = 512
PAGE_ALIGN = 4096

FATK_MAGIC = b"FATK"
FATM_MAGIC = b"FATM"
AKB8_MAGIC = b"AKB8"

# Canonical Abanto-UIR (AUIR, target_arch = 0xFFFF) constants matching
# `contracts/kernel-abi/src/auir.rs` byte-for-byte.
AUIR_MAGIC = b"AUIR"
AUIR_FORMAT_VERSION = 1
AUIR_TARGET_ARCH_UNIVERSAL = 0xFFFF
AUIR_HEADER_BYTES = 32
AUIR_SECTION_ENTRY_BYTES = 24
AUIR_FLAG_HAS_UNIVERSAL_IR = 1 << 0
AUIR_SECTION_UNIVERSAL_IR = 1
AUIR_SECTION_NATIVE_SLICE = 2
AUIR_SECTION_MANIFEST = 3

ARCH_SPECS = [
    ("x86_64", 1, 0x003E, 1 << 0),
    ("aarch64", 2, 0x00B7, 1 << 1),
    ("riscv64", 3, 0x00F3, 1 << 2),
]

# Pure Ring-0 kernel container carries ONLY AKB8 kernels across all 3 CPU architectures.
KERNEL_ARTIFACT_SPEC = ("abanto-kernel.akb", b"AKB8", 1)

# Eight isolated Ring-3 device classes packaged inside the single universal `abanto-drivers.adm`.
ABANTO_DRIVER_MAGIC = 0x41424E44
_CAP_RW_MMIO_DMA_IRQ = (1 << 0) | (1 << 1) | (1 << 3) | (1 << 4) | (1 << 5)
_CAP_DISPLAY_OWN = 1 << 6
_CAP_INPUT_OWN = 1 << 7
UNIFIED_ADM8_CLASSES = [
    ("nvme", "NVMe/VirtIO-blk", 5, 0x00010001, _CAP_RW_MMIO_DMA_IRQ, 16384),
    ("usb", "USB xHCI/HID", 7, 0x00010002, _CAP_RW_MMIO_DMA_IRQ, 16384),
    ("gpu", "GOP/VirtIO-GPU", 1, 0x00010003, _CAP_RW_MMIO_DMA_IRQ | _CAP_DISPLAY_OWN, 32768),
    ("network", "e1000e/VirtIO-Net/Wi-Fi", 10, 0x00010004, _CAP_RW_MMIO_DMA_IRQ, 16384),
    ("audio", "Intel HDA/Audio DSP", 3, 0x00010005, _CAP_RW_MMIO_DMA_IRQ, 12288),
    ("input", "HID Keyboard/Tablet/Touch", 12, 0x00010006, (1 << 0) | (1 << 3) | (1 << 5) | _CAP_INPUT_OWN, 8192),
    ("power", "ACPI/Power/Thermal", 16, 0x00010007, (1 << 0) | (1 << 3) | (1 << 5), 8192),
    ("afs_ultima", "AFS-ULTIMA FS (v25)", 4, 0x00010008, _CAP_RW_MMIO_DMA_IRQ, 32768),
]

# Forbidden legacy per-arch and scattered driver directories under /ABANTO/ on the ESP.
FORBIDDEN_ESP_DIRS = ("X64", "AA64", "RV64", "DRIVERS")


def align_up(value: int, align: int) -> int:
    return (value + align - 1) & ~(align - 1)


def _envelope8(magic: bytes, kind: int, flags: int, payload_bytes: int, seal_offset: int, seal_bytes: int) -> bytes:
    # 32-byte AbantoEnvelope8 (ver=8, arch_mask=0x0007, abi=(1<<16)|1)
    return struct.pack(
        "<4sHHHHIQII",
        magic,
        8,
        0x0007,
        kind,
        flags,
        (1 << 16) | 1,
        payload_bytes,
        seal_offset,
        seal_bytes,
    )


def _akb8_envelope(payload_bytes: int, seal_offset: int, seal_bytes: int) -> bytes:
    return _envelope8(AKB8_MAGIC, 1, 1, payload_bytes, seal_offset, seal_bytes)


def build_auir_container(
    kind_id: int,
    arch_slices: list[tuple[int, bytes]],
    universal_ir: bytes = b"",
    manifest_bytes: bytes = b"",
    abi_version: int = (1 << 16) | 1,
) -> bytes:
    """Packs a single universal AUIR (target_arch = 0xFFFF) container matching `auir.rs`."""
    sections: list[tuple[int, int, bytes]] = []
    flags = 0
    if universal_ir:
        sections.append((AUIR_TARGET_ARCH_UNIVERSAL, AUIR_SECTION_UNIVERSAL_IR, universal_ir))
        flags |= AUIR_FLAG_HAS_UNIVERSAL_IR
    if manifest_bytes:
        sections.append((AUIR_TARGET_ARCH_UNIVERSAL, AUIR_SECTION_MANIFEST, manifest_bytes))
    for arch_id, blob in arch_slices:
        sections.append((arch_id, AUIR_SECTION_NATIVE_SLICE, blob))
    if not sections:
        raise ValueError("AUIR container requires at least one section")

    cursor = AUIR_HEADER_BYTES + len(sections) * AUIR_SECTION_ENTRY_BYTES
    entries_raw = bytearray()
    payload_raw = bytearray()
    for arch_id, sec_kind, blob in sections:
        entries_raw += struct.pack("<HHIQQ", arch_id, sec_kind, 0, cursor, len(blob))
        payload_raw += blob
        cursor += len(blob)

    total_bytes = cursor
    hdr_zero = struct.pack(
        "<4sHHHHIIIII",
        AUIR_MAGIC,
        AUIR_FORMAT_VERSION,
        AUIR_TARGET_ARCH_UNIVERSAL,
        kind_id,
        flags,
        abi_version,
        len(sections),
        0,
        total_bytes,
        0,
    )
    buf = bytearray(hdr_zero) + entries_raw + payload_raw
    crc = zlib.crc32(buf) & 0xFFFFFFFF
    struct.pack_into("<I", buf, 28, crc)
    return bytes(buf)


def verify_auir_container(
    data: bytes,
    expected_kind: int | None = None,
    require_arches: tuple[int, ...] = (),
) -> dict:
    """Validates an AUIR (0xFFFF) container header, target_arch, CRC-32, and section table."""
    if len(data) < AUIR_HEADER_BYTES:
        raise ValueError("AUIR container too small")
    magic, ver, target_arch, kind_id, flags, abi_ver, sec_count, reserved, total_bytes, crc = (
        struct.unpack_from("<4sHHHHIIIII", data, 0)
    )
    if magic != AUIR_MAGIC:
        raise ValueError(f"Invalid AUIR magic: {magic!r}")
    if ver != AUIR_FORMAT_VERSION or target_arch != AUIR_TARGET_ARCH_UNIVERSAL or reserved != 0:
        raise ValueError(
            f"Invalid AUIR header (ver={ver}, target_arch=0x{target_arch:04x}, reserved={reserved})"
        )
    if kind_id < 2 or kind_id > 5 or sec_count == 0:
        raise ValueError(f"Invalid AUIR kind/section_count (kind={kind_id}, count={sec_count})")
    if expected_kind is not None and kind_id != expected_kind:
        raise ValueError(f"AUIR kind mismatch: expected {expected_kind}, got {kind_id}")
    if total_bytes > len(data) or total_bytes < AUIR_HEADER_BYTES + sec_count * AUIR_SECTION_ENTRY_BYTES:
        raise ValueError("AUIR payload_bytes out of bounds")

    bounded = bytearray(data[:total_bytes])
    struct.pack_into("<I", bounded, 28, 0)
    computed = zlib.crc32(bounded) & 0xFFFFFFFF
    if computed != crc:
        raise ValueError(f"AUIR CRC-32 mismatch (expected 0x{crc:08x}, got 0x{computed:08x})")

    native_arches: set[int] = set()
    has_universal_ir = False
    for idx in range(sec_count):
        e_off = AUIR_HEADER_BYTES + idx * AUIR_SECTION_ENTRY_BYTES
        arch_id, sec_kind, sec_res, s_off, s_sz = struct.unpack_from("<HHIQQ", bounded, e_off)
        if sec_res != 0 or s_off + s_sz > total_bytes:
            raise ValueError(f"Invalid AUIR section entry {idx}")
        if arch_id == AUIR_TARGET_ARCH_UNIVERSAL and sec_kind == AUIR_SECTION_UNIVERSAL_IR:
            has_universal_ir = True
        elif sec_kind == AUIR_SECTION_NATIVE_SLICE:
            native_arches.add(arch_id)

    missing_arches = [a for a in require_arches if a not in native_arches]
    if missing_arches:
        raise ValueError(f"AUIR container missing native slices for arches: {missing_arches}")
    return {
        "kind": kind_id,
        "target_arch": f"0x{target_arch:04X}",
        "flags": flags,
        "abi_version": f"0x{abi_ver:08X}",
        "section_count": sec_count,
        "has_universal_ir": has_universal_ir,
        "native_arches": sorted(native_arches),
        "bytes": total_bytes,
    }


def build_unified_drivers_bundle() -> bytes:
    """Builds the single universal `abanto-drivers.adm` (AUIR 0xFFFF) bundle carrying all 8
    isolated Ring-3 device driver classes (selected dynamically by PCIe/ACPI/DTB/USB probing)."""
    total_nominal = sum(item[5] for item in UNIFIED_ADM8_CLASSES)
    bundle_env = _envelope8(b"ADM8", 4, 1 | (1 << 2), total_nominal, 32 + total_nominal, 64)
    ir_parts = bytearray(b"UIR0" + struct.pack("<HHH", AUIR_TARGET_ARCH_UNIVERSAL, 4, len(UNIFIED_ADM8_CLASSES)))
    manifest_records = bytearray()
    class_index: list[dict] = []
    for bit, (key, label, cat, dev_id, caps, nom_bytes) in enumerate(UNIFIED_ADM8_CLASSES):
        # 32-byte AbantoDriverManifest matching `#[repr(C)]` layout in `contracts/driver-api/src/lib.rs`
        manifest_records += struct.pack(
            "<IHHHBBII4xQ",
            ABANTO_DRIVER_MAGIC,
            1,
            1,
            cat,
            0,  # AbantoDriverIsolation::IsolatedDomain
            0x07,  # ENV8_ARCH_ALL (x86_64 | aarch64 | riscv64)
            0,
            dev_id,
            caps,
        )
        ir_parts += struct.pack("<HHI", AUIR_TARGET_ARCH_UNIVERSAL, cat, dev_id)
        class_index.append(
            {
                "id": key,
                "label": label,
                "probe_bit": bit,
                "category": cat,
                "device_id": f"0x{dev_id:08x}",
                "isolation": "IsolatedDomain",
            }
        )
    meta = json.dumps(
        {
            "bundle": "abanto-drivers.adm",
            "target_arch": "0xFFFF",
            "auto_probe": ["pcie", "acpi", "dtb", "usb"],
            "classes": class_index,
        },
        separators=(",", ":"),
    ).encode("utf-8")
    return build_auir_container(
        kind_id=4,
        arch_slices=[],
        universal_ir=bytes(ir_parts),
        manifest_bytes=bundle_env + bytes(manifest_records) + meta,
    )


def build_polyglot_container(boot_root: Path, out_akb_path: Path) -> dict:
    """Packs ONLY the 3 pure Ring-0 kernel ELFs (`AKB8` x86_64/aarch64/riscv64) into one
    `abanto-kernel.akb` (`FATK`) container (zero OS, GUI, app, or driver inside Ring-0)."""
    payload_blobs: list[dict] = []
    filename, kind_magic, kind_id = KERNEL_ARTIFACT_SPEC
    for arch_name, arch_id, elf_machine, arch_bit in ARCH_SPECS:
        fpath = boot_root / arch_name / filename
        if not fpath.is_file():
            raise FileNotFoundError(f"Missing pure Ring-0 kernel ELF: {fpath}")
        data = fpath.read_bytes()
        if len(data) < 64 or data[:4] != b"\x7fELF":
            raise ValueError(f"Invalid ELF64 header in {fpath}")
        e_machine = struct.unpack_from("<H", data, 18)[0]
        if e_machine != elf_machine:
            raise ValueError(
                f"ELF e_machine mismatch in {fpath}: expected 0x{elf_machine:04x}, got 0x{e_machine:04x}"
            )
        payload_blobs.append(
            {
                "arch": arch_name,
                "arch_id": arch_id,
                "arch_bit": arch_bit,
                "elf_machine": elf_machine,
                "filename": filename,
                "kind_magic": kind_magic,
                "kind_id": kind_id,
                "data": data,
                "sha256": hashlib.sha256(data).digest(),
            }
        )

    # Layout (Pure Ring-0 Kernel Container — ZERO OS/GUI/app/driver inside):
    # 0..64: FATK Header (64 bytes)
    # 64..96: Canonical 32-byte AKB8 AbantoEnvelope8 (ENV8_ARCH_ALL)
    # 96..288: 3 * 64-byte FATK Arch Directory entries (x86_64, aarch64, riscv64 kernels)
    # 288..: FATM Header (32 bytes) + 3 * 64-byte FATM AKB8 Kernel entries
    # Page-aligned payloads starting at PAGE_ALIGN (4096)
    fatk_header_size = 64
    akb8_env_size = 32
    fatk_dir_size = len(ARCH_SPECS) * 64
    fatm_offset = fatk_header_size + akb8_env_size + fatk_dir_size
    fatm_header_size = 32
    fatm_entries_size = len(payload_blobs) * 64
    fatm_size = fatm_header_size + fatm_entries_size

    cursor = align_up(fatm_offset + fatm_size, PAGE_ALIGN)
    for item in payload_blobs:
        item["offset"] = cursor
        item["size"] = len(item["data"])
        cursor = align_up(cursor + item["size"], PAGE_ALIGN)

    seal_offset = cursor
    seal_bytes = 32
    total_size = seal_offset + seal_bytes

    buf = bytearray(total_size)

    # Embed 32-byte AKB8 envelope right after FATK header
    akb8 = _akb8_envelope(seal_offset - (fatk_header_size + akb8_env_size), seal_offset, seal_bytes)
    buf[fatk_header_size : fatk_header_size + akb8_env_size] = akb8

    # Write 3 FATK Arch Directory entries (kernel AKB8 entry per architecture)
    dir_pos = fatk_header_size + akb8_env_size
    for arch_name, arch_id, elf_machine, arch_bit in ARCH_SPECS:
        k_item = next(
            b for b in payload_blobs if b["arch"] == arch_name and b["kind_magic"] == b"AKB8"
        )
        entry = struct.pack(
            "<HHIQQ32s8s",
            arch_id,
            elf_machine,
            arch_bit,
            k_item["offset"],
            k_item["size"],
            k_item["sha256"],
            b"AKB8\x00\x00\x00\x00",
        )
        buf[dir_pos : dir_pos + 64] = entry
        dir_pos += 64

    # Write FATM Header + 3 Pure Ring-0 Kernel Entries (AKB8 only)
    fatm_hdr = struct.pack(
        "<4sHHIIQ8s",
        FATM_MAGIC,
        1,
        len(payload_blobs),
        len(ARCH_SPECS),
        0x0007,
        total_size,
        b"ABANTOV9",
    )
    buf[fatm_offset : fatm_offset + 32] = fatm_hdr

    m_pos = fatm_offset + 32
    for item in payload_blobs:
        entry = struct.pack(
            "<4sHHQQ32s8s",
            item["kind_magic"],
            item["arch_id"],
            item["elf_machine"],
            item["offset"],
            item["size"],
            item["sha256"],
            item["filename"][:8].encode("ascii").ljust(8, b"\x00"),
        )
        buf[m_pos : m_pos + 64] = entry
        m_pos += 64

    # Write payloads
    for item in payload_blobs:
        buf[item["offset"] : item["offset"] + item["size"]] = item["data"]

    # Write FATK header with CRC32=0, compute SHA-256 seal & header CRC32
    fatk_hdr_zero = struct.pack(
        "<4sHHIQQQI24s",
        FATK_MAGIC,
        1,
        len(ARCH_SPECS),
        0x0007,
        fatm_offset,
        fatm_size,
        total_size,
        0,
        b"ABANTO-FATK-KERN-V9\x00\x00\x00\x00\x00",
    )
    buf[0:64] = fatk_hdr_zero

    digest = hashlib.sha256(buf[:seal_offset]).digest()
    buf[seal_offset : seal_offset + seal_bytes] = digest

    crc = zlib.crc32(buf) & 0xFFFFFFFF
    fatk_hdr_final = struct.pack(
        "<4sHHIQQQI24s",
        FATK_MAGIC,
        1,
        len(ARCH_SPECS),
        0x0007,
        fatm_offset,
        fatm_size,
        total_size,
        crc,
        b"ABANTO-FATK-KERN-V9\x00\x00\x00\x00\x00",
    )
    buf[0:64] = fatk_hdr_final

    out_akb_path.parent.mkdir(parents=True, exist_ok=True)
    out_akb_path.write_bytes(buf)

    manifest = {
        "format": "Pure Ring-0 FATK Kernel Container",
        "version": 1,
        "container_path": str(out_akb_path),
        "total_bytes": total_size,
        "crc32": f"0x{crc:08x}",
        "sha256": hashlib.sha256(buf).hexdigest(),
        "arches": [a[0] for a in ARCH_SPECS],
        "artifacts": [
            {
                "arch": item["arch"],
                "filename": item["filename"],
                "kind": item["kind_magic"].decode("ascii"),
                "elf_machine": f"0x{item['elf_machine']:04x}",
                "offset": item["offset"],
                "size": item["size"],
                "sha256": item["sha256"].hex(),
            }
            for item in payload_blobs
        ],
    }
    return manifest


def _dos_short_name(name: str) -> bytes:
    upper = name.upper()
    if "." in upper:
        stem, ext = upper.rsplit(".", 1)
    else:
        stem, ext = upper, ""
    stem = "".join(c if c.isalnum() or c in "_-" else "_" for c in stem)[:8].ljust(8)
    ext = "".join(c if c.isalnum() else "_" for c in ext)[:3].ljust(3)
    return (stem + ext).encode("ascii")


def _fat_dir_entry(short_name_11: bytes, attr: int, first_cluster: int, size: int) -> bytes:
    hi = (first_cluster >> 16) & 0xFFFF
    lo = first_cluster & 0xFFFF
    return struct.pack(
        "<11sBBBHHHHHHHI",
        short_name_11,
        attr,
        0,
        0,
        0,
        0x599E,
        0x599E,
        hi,
        0,
        0x599E,
        lo,
        size,
    )


def _build_fat32_esp(
    files_tree: dict[str, dict[str, bytes]],
    part_sectors: int,
    hidden_sectors: int = 0,
) -> bytearray:
    """Formats a spec-compliant FAT32 EFI System Partition (>= 65,525 clusters) for UEFI/EDK2."""
    reserved_sectors = 32
    num_fats = 2
    # Use 512-byte clusters so even ~36 MiB ESP exceeds the mandatory 65,525-cluster FAT32 threshold.
    spc = 1
    fat_sectors = align_up(((part_sectors // spc) + 2) * 4, SECTOR_SIZE) // SECTOR_SIZE
    data_start_sector = reserved_sectors + num_fats * fat_sectors
    total_clusters = (part_sectors - data_start_sector) // spc
    if total_clusters < 65525:
        raise ValueError(
            f"FAT32 ESP requires >= 65,525 clusters for UEFI/EDK2 compliance (got {total_clusters})"
        )

    img = bytearray(part_sectors * SECTOR_SIZE)

    # Boot sector / BPB
    bpb = bytearray(512)
    bpb[0:3] = b"\xEB\x58\x90"
    bpb[3:11] = b"ABANTO90"
    struct.pack_into("<H", bpb, 11, SECTOR_SIZE)
    bpb[13] = spc
    struct.pack_into("<H", bpb, 14, reserved_sectors)
    bpb[16] = num_fats
    struct.pack_into("<H", bpb, 17, 0)
    struct.pack_into("<H", bpb, 19, 0)
    bpb[21] = 0xF8
    struct.pack_into("<H", bpb, 22, 0)
    struct.pack_into("<H", bpb, 24, 63)
    struct.pack_into("<H", bpb, 26, 255)
    struct.pack_into("<I", bpb, 28, hidden_sectors)
    struct.pack_into("<I", bpb, 32, part_sectors)
    struct.pack_into("<I", bpb, 36, fat_sectors)
    struct.pack_into("<H", bpb, 40, 0)
    struct.pack_into("<H", bpb, 42, 0)
    struct.pack_into("<I", bpb, 44, 2)  # Root cluster = 2
    struct.pack_into("<H", bpb, 48, 1)  # FSInfo sector = 1
    struct.pack_into("<H", bpb, 50, 6)  # Backup boot = 6
    bpb[64] = 0x80
    bpb[66] = 0x29
    struct.pack_into("<I", bpb, 67, 0xAB90_2026)
    bpb[71:82] = b"ABANTO-ESP "
    bpb[82:90] = b"FAT32   "
    bpb[510:512] = b"\x55\xAA"
    img[0:512] = bpb
    img[6 * 512 : 7 * 512] = bpb

    fat = [0] * (total_clusters + 2)
    fat[0] = 0x0FFFFFF8
    fat[1] = 0x0FFFFFFF

    cluster_bytes = spc * SECTOR_SIZE
    next_cluster = 2

    def alloc_chain(byte_len: int) -> int:
        nonlocal next_cluster
        needed = max(1, (byte_len + cluster_bytes - 1) // cluster_bytes)
        if next_cluster + needed > total_clusters + 2:
            raise ValueError("FAT32 ESP out of data clusters")
        start = next_cluster
        for i in range(needed):
            c = next_cluster + i
            fat[c] = (c + 1) if (i + 1 < needed) else 0x0FFFFFFF
        next_cluster += needed
        return start

    def write_cluster_data(start_cluster: int, data: bytes) -> None:
        c = start_cluster
        pos = 0
        while pos < len(data) or (pos == 0 and len(data) == 0):
            sec = data_start_sector + (c - 2) * spc
            off = sec * SECTOR_SIZE
            chunk = data[pos : pos + cluster_bytes]
            img[off : off + len(chunk)] = chunk
            pos += len(chunk)
            nxt = fat[c]
            if nxt >= 0x0FFFFFF8 or nxt == 0:
                break
            c = nxt

    def _check_dir_fit(label: str, raw: bytearray) -> bytes:
        if len(raw) > cluster_bytes:
            raise ValueError(f"FAT32 directory {label} exceeds 1 cluster ({len(raw)} > {cluster_bytes})")
        return bytes(raw)

    # Allocate directories: root (cluster 2), ABANTO, BOOT (optional), EFI/BOOT (optional), ABANTO subdirs
    root_cluster = alloc_chain(cluster_bytes)
    abanto_cluster = alloc_chain(cluster_bytes)
    efi_boot_files = files_tree.get("__EFI_BOOT__", {})
    efi_cluster = alloc_chain(cluster_bytes) if efi_boot_files else 0
    boot_efi_cluster = alloc_chain(cluster_bytes) if efi_boot_files else 0
    root_boot_files = files_tree.get("__BOOT__", {})
    root_boot_cluster = alloc_chain(cluster_bytes) if root_boot_files else 0
    subdir_clusters: dict[str, int] = {}
    for dname in files_tree:
        if dname not in ("", "__EFI_BOOT__", "__BOOT__"):
            subdir_clusters[dname] = alloc_chain(cluster_bytes)

    # Root directory entries -> ABANTO (plus BOOT and optional EFI)
    root_dir = bytearray(cluster_bytes)
    root_dir[0:32] = _fat_dir_entry(b"ABANTO-ESP ", 0x08, 0, 0)
    rslot = 32
    root_dir[rslot : rslot + 32] = _fat_dir_entry(_dos_short_name("ABANTO"), 0x10, abanto_cluster, 0)
    rslot += 32
    if root_boot_cluster:
        root_dir[rslot : rslot + 32] = _fat_dir_entry(_dos_short_name("BOOT"), 0x10, root_boot_cluster, 0)
        rslot += 32
    if efi_cluster:
        root_dir[rslot : rslot + 32] = _fat_dir_entry(_dos_short_name("EFI"), 0x10, efi_cluster, 0)
        rslot += 32
    write_cluster_data(root_cluster, _check_dir_fit("/", root_dir))

    # /BOOT/ABANTKRN.AKB (single universal FATK kernel container)
    if root_boot_cluster:
        rboot_dir = bytearray(cluster_bytes)
        rboot_dir[0:32] = _fat_dir_entry(b".          ", 0x10, root_boot_cluster, 0)
        rboot_dir[32:64] = _fat_dir_entry(b"..         ", 0x10, 0, 0)
        rbslot = 64
        for fname, fdata in root_boot_files.items():
            fc = alloc_chain(len(fdata))
            write_cluster_data(fc, fdata)
            rboot_dir[rbslot : rbslot + 32] = _fat_dir_entry(_dos_short_name(fname), 0x20, fc, len(fdata))
            rbslot += 32
        write_cluster_data(root_boot_cluster, _check_dir_fit("/BOOT", rboot_dir))

    # /EFI/BOOT/{BOOTX64.EFI, BOOTAA64.EFI}
    if efi_cluster and boot_efi_cluster:
        efi_dir = bytearray(cluster_bytes)
        efi_dir[0:32] = _fat_dir_entry(b".          ", 0x10, efi_cluster, 0)
        efi_dir[32:64] = _fat_dir_entry(b"..         ", 0x10, 0, 0)
        efi_dir[64:96] = _fat_dir_entry(_dos_short_name("BOOT"), 0x10, boot_efi_cluster, 0)
        write_cluster_data(efi_cluster, _check_dir_fit("/EFI", efi_dir))

        bdir = bytearray(cluster_bytes)
        bdir[0:32] = _fat_dir_entry(b".          ", 0x10, boot_efi_cluster, 0)
        bdir[32:64] = _fat_dir_entry(b"..         ", 0x10, efi_cluster, 0)
        bslot = 64
        for fname, fdata in efi_boot_files.items():
            fc = alloc_chain(len(fdata))
            write_cluster_data(fc, fdata)
            bdir[bslot : bslot + 32] = _fat_dir_entry(_dos_short_name(fname), 0x20, fc, len(fdata))
            bslot += 32
        write_cluster_data(boot_efi_cluster, _check_dir_fit("/EFI/BOOT", bdir))

    # /ABANTO directory entries (single universal AUIR 0xFFFF files + DRIVERS subdir)
    abanto_dir = bytearray(cluster_bytes)
    abanto_dir[0:32] = _fat_dir_entry(b".          ", 0x10, abanto_cluster, 0)
    abanto_dir[32:64] = _fat_dir_entry(b"..         ", 0x10, 0, 0)
    slot = 64

    for dname, dclust in subdir_clusters.items():
        abanto_dir[slot : slot + 32] = _fat_dir_entry(_dos_short_name(dname), 0x10, dclust, 0)
        slot += 32

        sdir = bytearray(cluster_bytes)
        sdir[0:32] = _fat_dir_entry(b".          ", 0x10, dclust, 0)
        sdir[32:64] = _fat_dir_entry(b"..         ", 0x10, abanto_cluster, 0)
        sslot = 64
        for fname, fdata in files_tree[dname].items():
            fc = alloc_chain(len(fdata))
            write_cluster_data(fc, fdata)
            sdir[sslot : sslot + 32] = _fat_dir_entry(_dos_short_name(fname), 0x20, fc, len(fdata))
            sslot += 32
        write_cluster_data(dclust, _check_dir_fit(f"/ABANTO/{dname}", sdir))

    for fname, fdata in files_tree.get("", {}).items():
        fc = alloc_chain(len(fdata))
        write_cluster_data(fc, fdata)
        abanto_dir[slot : slot + 32] = _fat_dir_entry(_dos_short_name(fname), 0x20, fc, len(fdata))
        slot += 32

    write_cluster_data(abanto_cluster, _check_dir_fit("/ABANTO", abanto_dir))

    # Write primary & backup FSInfo sectors with exact free/next cluster counts
    used_clusters = next_cluster - 2
    free_clusters = max(0, total_clusters - used_clusters)
    fsinfo = bytearray(512)
    struct.pack_into("<I", fsinfo, 0, 0x41615252)
    struct.pack_into("<I", fsinfo, 484, 0x61417272)
    struct.pack_into("<I", fsinfo, 488, free_clusters)
    struct.pack_into("<I", fsinfo, 492, next_cluster)
    fsinfo[510:512] = b"\x55\xAA"
    img[512:1024] = fsinfo
    img[7 * 512 : 8 * 512] = fsinfo

    # Write both FAT copies
    fat_raw = bytearray(fat_sectors * SECTOR_SIZE)
    for idx, val in enumerate(fat):
        if idx * 4 + 4 <= len(fat_raw):
            struct.pack_into("<I", fat_raw, idx * 4, val)
    for copy_idx in range(num_fats):
        off = (reserved_sectors + copy_idx * fat_sectors) * SECTOR_SIZE
        img[off : off + len(fat_raw)] = fat_raw

    return img


def _utf16_name_72(name: str) -> bytes:
    enc = name.encode("utf-16-le")[:72]
    return enc.ljust(72, b"\x00")


def build_universal_image(
    universal_root: Path,
    out_img_path: Path,
    out_akb_path: Path | None = None,
) -> dict:
    """Builds Polyglot FATK+FATM `abanto-kernel.akb` and `dist/abanto-universal.img`."""
    boot_root = universal_root / "target" / "abanto-boot"
    if out_akb_path is None:
        out_akb_path = boot_root / "abanto-kernel.akb"

    manifest = build_polyglot_container(boot_root, out_akb_path)
    container_bytes = out_akb_path.read_bytes()

    # Copy universal container to dist/abanto-kernel.akb alongside dist/abanto-universal.img
    out_img_path.parent.mkdir(parents=True, exist_ok=True)
    (out_img_path.parent / "abanto-kernel.akb").write_bytes(container_bytes)

    # Build ONE universal AUIR (target_arch = 0xFFFF) file per layer:
    #   abanto-os.aos (/ABANTO/OS.AOS), asutra-gui.aui (/ABANTO/GUI.AUI),
    #   abanto-drivers.adm (/ABANTO/DRIVERS.ADM), hello-world.aep (/ABANTO/APP.AEP).
    auir_artifacts: dict[str, tuple[str, bytes]] = {}
    auir_meta: dict[str, dict] = {}
    for filename, short_name, kind_id in (
        ("abanto-os.aos", "OS.AOS", 2),
        ("asutra-gui.aui", "GUI.AUI", 3),
        ("hello-world.aep", "APP.AEP", 5),
    ):
        arch_slices = [
            (arch_id, (boot_root / arch_name / filename).read_bytes())
            for arch_name, arch_id, _, _ in ARCH_SPECS
        ]
        ir_stub = b"UIR0" + struct.pack("<HHI", AUIR_TARGET_ARCH_UNIVERSAL, kind_id, 0x0007)
        auir_bytes = build_auir_container(kind_id=kind_id, arch_slices=arch_slices, universal_ir=ir_stub)
        auir_meta[filename] = verify_auir_container(
            auir_bytes,
            expected_kind=kind_id,
            require_arches=(1, 2, 3),
        )
        auir_artifacts[filename] = (short_name, auir_bytes)
        (out_img_path.parent / filename).write_bytes(auir_bytes)

    unified_drivers_bytes = build_unified_drivers_bundle()
    auir_meta["abanto-drivers.adm"] = verify_auir_container(unified_drivers_bytes, expected_kind=4)
    (out_img_path.parent / "abanto-drivers.adm").write_bytes(unified_drivers_bytes)

    manifest["layout"] = "single-file-per-layer-auir-0xffff"
    manifest["universal_auir"] = auir_meta
    manifest["unified_driver_bundle"] = "abanto-drivers.adm"
    manifest["driver_classes"] = [item[0] for item in UNIFIED_ADM8_CLASSES]
    manifest_bytes = json.dumps(manifest, indent=2).encode("utf-8")

    files_tree: dict[str, dict[str, bytes]] = {
        "__BOOT__": {
            "ABANTKRN.AKB": container_bytes,
        },
        "": {
            "OS.AOS": auir_artifacts["abanto-os.aos"][1],
            "GUI.AUI": auir_artifacts["asutra-gui.aui"][1],
            "DRIVERS.ADM": unified_drivers_bytes,
            "APP.AEP": auir_artifacts["hello-world.aep"][1],
            "MANIFEST.JSN": manifest_bytes,
        },
    }
    total_payload_bytes = len(container_bytes) + sum(len(v) for v in files_tree[""].values())

    # Embed native UEFI fast-bootloaders (/EFI/BOOT/BOOTX64.EFI, BOOTAA64.EFI) when built.
    efi_boot_dir = boot_root / "efi"
    efi_entries: dict[str, bytes] = {}
    for efi_name in ("BOOTX64.EFI", "BOOTAA64.EFI"):
        epath = efi_boot_dir / efi_name
        if epath.is_file():
            edata = epath.read_bytes()
            if len(edata) < 64 or edata[:2] != b"MZ":
                raise ValueError(f"Invalid PE32+ EFI header in {epath}")
            efi_entries[efi_name] = edata
            total_payload_bytes += len(edata)
    if efi_entries:
        files_tree["__EFI_BOOT__"] = efi_entries
        manifest["uefi_loaders"] = sorted(efi_entries.keys())
        files_tree[""]["MANIFEST.JSN"] = json.dumps(manifest, indent=2).encode("utf-8")

    # Size ESP partition >= 36 MiB so spc=1 always yields >= 65,525 FAT32 clusters (UEFI/EDK2 spec).
    esp_bytes = max(36 * 1024 * 1024, align_up(total_payload_bytes + 4 * 1024 * 1024, 1024 * 1024))
    esp_sectors = esp_bytes // SECTOR_SIZE
    raw_part_bytes = align_up(len(container_bytes) + 512 * 1024, 1024 * 1024)
    raw_part_sectors = raw_part_bytes // SECTOR_SIZE

    p1_start = 2048
    p1_end = p1_start + esp_sectors - 1
    p2_start = p1_end + 1
    p2_end = p2_start + raw_part_sectors - 1
    total_sectors = p2_end + 64  # room for backup GPT (33 sectors)

    disk = bytearray(total_sectors * SECTOR_SIZE)

    # LBA 0: Protective MBR
    mbr_part = struct.pack(
        "<B3sB3sII",
        0x00,
        b"\x00\x02\x00",
        0xEE,
        b"\xFF\xFF\xFF",
        1,
        min(0xFFFFFFFF, total_sectors - 1),
    )
    disk[446:462] = mbr_part
    disk[510:512] = b"\x55\xAA"

    # Partition 1: FAT32 ESP
    esp_img = _build_fat32_esp(files_tree, esp_sectors, hidden_sectors=p1_start)
    disk[p1_start * SECTOR_SIZE : (p1_end + 1) * SECTOR_SIZE] = esp_img

    # Partition 2: Raw Polyglot FATK+FATM container
    disk[p2_start * SECTOR_SIZE : p2_start * SECTOR_SIZE + len(container_bytes)] = container_bytes

    # GPT Partition Entries (128 entries * 128 bytes = 32 sectors)
    entries = bytearray(128 * 128)
    esp_type_guid = uuid.UUID("C12A7328-F81F-11D2-BA4B-00A0C93EC93B").bytes_le
    raw_type_guid = uuid.UUID("AB900001-4142-414E-544F-563900000001").bytes_le
    p1_guid = uuid.uuid5(uuid.NAMESPACE_DNS, "abanto-esp.abanto.local").bytes_le
    p2_guid = uuid.uuid5(uuid.NAMESPACE_DNS, "abanto-fatk.abanto.local").bytes_le
    disk_guid = uuid.uuid5(uuid.NAMESPACE_DNS, "abanto-universal-v9.abanto.local").bytes_le

    entries[0:128] = struct.pack(
        "<16s16sQQQ72s",
        esp_type_guid,
        p1_guid,
        p1_start,
        p1_end,
        0,
        _utf16_name_72("ABANTO-ESP"),
    )
    entries[128:256] = struct.pack(
        "<16s16sQQQ72s",
        raw_type_guid,
        p2_guid,
        p2_start,
        p2_end,
        0,
        _utf16_name_72("ABANTO-FATK-KERN"),
    )
    entries_crc = zlib.crc32(entries) & 0xFFFFFFFF

    def make_gpt_header(current_lba: int, backup_lba: int, entries_lba: int) -> bytes:
        hdr = bytearray(512)
        struct.pack_into(
            "<8sIIIIQQQQ16sQIII",
            hdr,
            0,
            b"EFI PART",
            0x00010000,
            92,
            0,
            0,
            current_lba,
            backup_lba,
            34,
            total_sectors - 34,
            disk_guid,
            entries_lba,
            128,
            128,
            entries_crc,
        )
        hcrc = zlib.crc32(hdr[:92]) & 0xFFFFFFFF
        struct.pack_into("<I", hdr, 16, hcrc)
        return bytes(hdr)

    primary_lba = 1
    backup_lba = total_sectors - 1
    backup_entries_lba = total_sectors - 33

    disk[primary_lba * SECTOR_SIZE : (primary_lba + 1) * SECTOR_SIZE] = make_gpt_header(
        primary_lba, backup_lba, 2
    )
    disk[2 * SECTOR_SIZE : 34 * SECTOR_SIZE] = entries

    disk[backup_entries_lba * SECTOR_SIZE : backup_lba * SECTOR_SIZE] = entries
    disk[backup_lba * SECTOR_SIZE : total_sectors * SECTOR_SIZE] = make_gpt_header(
        backup_lba, primary_lba, backup_entries_lba
    )

    out_img_path.write_bytes(disk)
    manifest["image_path"] = str(out_img_path)
    manifest["image_bytes"] = len(disk)
    manifest["image_sha256"] = hashlib.sha256(disk).hexdigest()
    return manifest


def _walk_fat32_esp(disk: bytes, p1_start: int) -> tuple[dict[str, bytes], set[str]]:
    """Walks a FAT32 ESP partition and returns a dict mapping `/PATH/FILE` -> exact bytes."""
    base = p1_start * SECTOR_SIZE
    bpb = disk[base : base + 512]
    bps = struct.unpack_from("<H", bpb, 11)[0]
    spc = bpb[13]
    res = struct.unpack_from("<H", bpb, 14)[0]
    nfats = bpb[16]
    fatsz = struct.unpack_from("<I", bpb, 36)[0]
    root_cluster = struct.unpack_from("<I", bpb, 44)[0]
    fat_off = base + res * bps
    data_off = base + (res + nfats * fatsz) * bps
    cluster_bytes = bps * spc

    def read_chain(start_cluster: int, max_len: int | None = None) -> bytes:
        out = bytearray()
        c = start_cluster
        seen: set[int] = set()
        while 2 <= c < 0x0FFFFFF8 and c not in seen:
            seen.add(c)
            off = data_off + (c - 2) * cluster_bytes
            out += disk[off : off + cluster_bytes]
            if max_len is not None and len(out) >= max_len:
                return bytes(out[:max_len])
            c = struct.unpack_from("<I", disk, fat_off + c * 4)[0] & 0x0FFFFFFF
        return bytes(out[:max_len]) if max_len is not None else bytes(out)

    def format_83(raw11: bytes) -> str:
        stem = raw11[0:8].decode("ascii", errors="ignore").rstrip()
        ext = raw11[8:11].decode("ascii", errors="ignore").rstrip()
        return f"{stem}.{ext}" if ext else stem

    files: dict[str, bytes] = {}
    dirs_seen: set[str] = set()

    def scan_dir(cluster: int, prefix: str) -> None:
        raw = read_chain(cluster)
        for pos in range(0, len(raw), 32):
            ent = raw[pos : pos + 32]
            if len(ent) < 32 or ent[0] == 0x00:
                break
            if ent[0] == 0xE5:
                continue
            attr = ent[11]
            if attr & 0x08:  # volume label / LFN
                continue
            name = format_83(ent[0:11])
            if name in (".", ".."):
                continue
            hi = struct.unpack_from("<H", ent, 20)[0]
            lo = struct.unpack_from("<H", ent, 26)[0]
            fc = (hi << 16) | lo
            size = struct.unpack_from("<I", ent, 28)[0]
            full = f"{prefix}/{name}"
            if attr & 0x10:
                dirs_seen.add(full)
                scan_dir(fc, full)
            else:
                files[full] = read_chain(fc, size)

    scan_dir(root_cluster, "")
    return files, dirs_seen


def verify_universal_image(img_path: Path, container_path: Path | None = None) -> dict:
    """Validates MBR, GPT CRC32s, FAT32 ESP (>=65,525 clusters), single universal file set, and FATK/AUIR."""
    disk = img_path.read_bytes()
    if len(disk) < 4096 * SECTOR_SIZE:
        raise ValueError("Image too small")
    if disk[510:512] != b"\x55\xAA":
        raise ValueError("Missing protective MBR 0x55AA signature")

    # Verify Primary GPT Header
    gpt = bytearray(disk[SECTOR_SIZE : 2 * SECTOR_SIZE])
    if gpt[0:8] != b"EFI PART":
        raise ValueError("Missing EFI PART primary GPT signature")
    recorded_crc = struct.unpack_from("<I", gpt, 16)[0]
    struct.pack_into("<I", gpt, 16, 0)
    if (zlib.crc32(gpt[:92]) & 0xFFFFFFFF) != recorded_crc:
        raise ValueError("Primary GPT header CRC32 mismatch")

    entries = disk[2 * SECTOR_SIZE : 34 * SECTOR_SIZE]
    recorded_ecrc = struct.unpack_from("<I", gpt, 88)[0]
    if (zlib.crc32(entries) & 0xFFFFFFFF) != recorded_ecrc:
        raise ValueError("GPT partition entry array CRC32 mismatch")

    p1_start = struct.unpack_from("<Q", entries, 32)[0]
    p2_start = struct.unpack_from("<Q", entries, 128 + 32)[0]
    p2_end = struct.unpack_from("<Q", entries, 128 + 40)[0]

    # Verify FAT32 BPB & strict >= 65,525 cluster count on Partition 1
    esp = disk[p1_start * SECTOR_SIZE : (p1_start + 1) * SECTOR_SIZE]
    if esp[510:512] != b"\x55\xAA" or esp[82:90] != b"FAT32   ":
        raise ValueError("Partition 1 is not a valid FAT32 ESP")
    esp_spc = esp[13]
    esp_res = struct.unpack_from("<H", esp, 14)[0]
    esp_nfats = esp[16]
    esp_totsec = struct.unpack_from("<I", esp, 32)[0]
    esp_fatsz = struct.unpack_from("<I", esp, 36)[0]
    esp_clusters = (esp_totsec - (esp_res + esp_nfats * esp_fatsz)) // esp_spc
    if esp_clusters < 65525:
        raise ValueError(f"Partition 1 FAT32 has only {esp_clusters} clusters (< 65,525 UEFI requirement)")

    # Verify Polyglot FATK + FATM container on Partition 2
    p2_slice = disk[p2_start * SECTOR_SIZE : (p2_end + 1) * SECTOR_SIZE]
    if p2_slice[0:4] != FATK_MAGIC:
        raise ValueError("Partition 2 missing FATK magic")
    _, ver, arch_count, flags, fatm_off, fatm_sz, total_sz, crc = struct.unpack_from(
        "<4sHHIQQQI", p2_slice, 0
    )
    if ver != 1 or arch_count != 3 or (flags & 0x7) != 0x7:
        raise ValueError("Invalid FATK header fields")

    container = bytearray(p2_slice[:total_sz])
    struct.pack_into("<I", container, 36, 0)
    if (zlib.crc32(container) & 0xFFFFFFFF) != crc:
        raise ValueError("FATK container CRC32 mismatch")

    if container[64:68] != AKB8_MAGIC:
        raise ValueError("Missing canonical 32-byte AKB8 envelope inside FATK container")
    if container[fatm_off : fatm_off + 4] != FATM_MAGIC:
        raise ValueError("Missing FATM manifest header")

    fatm_count = struct.unpack_from("<H", container, fatm_off + 6)[0]
    if fatm_count != 3:
        raise ValueError(
            f"Pure Ring-0 FATK kernel must contain exactly 3 AKB8 kernels (x86_64/aarch64/riscv64), got {fatm_count}"
        )

    arches_found = set()
    for i in range(fatm_count):
        e_off = fatm_off + 32 + i * 64
        kmagic, arch_id, elf_mach, off, sz, sha_expected = struct.unpack_from(
            "<4sHHQQ32s", container, e_off
        )
        if kmagic != AKB8_MAGIC:
            raise ValueError(
                f"Pure Ring-0 kernel violation: non-AKB8 entry {kmagic!r} inside abanto-kernel.akb"
            )
        blob = bytes(container[off : off + sz])
        if blob[:4] != b"\x7fELF" or struct.unpack_from("<H", blob, 18)[0] != elf_mach:
            raise ValueError(f"Invalid embedded ELF in FATM entry {i}")
        if hashlib.sha256(blob).digest() != sha_expected:
            raise ValueError(f"SHA-256 mismatch in FATM entry {i}")
        arches_found.add(arch_id)
    if arches_found != {1, 2, 3}:
        raise ValueError(f"FATK kernel missing architectures: found {sorted(arches_found)}")

    if container_path is not None and container_path.is_file():
        if container_path.read_bytes() != p2_slice[:total_sz]:
            raise ValueError("Standalone abanto-kernel.akb differs from Partition 2")

    # Walk Partition 1 FAT32 ESP and enforce strictly ONE universal file per layer
    esp_files, esp_dirs = _walk_fat32_esp(disk, p1_start)
    for forbidden in FORBIDDEN_ESP_DIRS:
        fdir = f"/ABANTO/{forbidden}"
        if fdir in esp_dirs or any(p.startswith(fdir + "/") for p in esp_files):
            raise ValueError(f"Forbidden split directory present on ESP: {fdir}/")

    boot_akb = esp_files.get("/BOOT/ABANTKRN.AKB")
    if boot_akb is None or boot_akb != bytes(p2_slice[:total_sz]):
        raise ValueError("ESP /BOOT/ABANTKRN.AKB missing or differs from Partition 2 FATK container")

    auir_checks = (
        ("/ABANTO/OS.AOS", "abanto-os.aos", 2, (1, 2, 3)),
        ("/ABANTO/GUI.AUI", "asutra-gui.aui", 3, (1, 2, 3)),
        ("/ABANTO/DRIVERS.ADM", "abanto-drivers.adm", 4, ()),
        ("/ABANTO/APP.AEP", "hello-world.aep", 5, (1, 2, 3)),
    )
    for esp_path, dist_name, kind_id, req_arches in auir_checks:
        blob = esp_files.get(esp_path)
        if blob is None:
            raise ValueError(f"Missing single universal AUIR file on ESP: {esp_path}")
        verify_auir_container(blob, expected_kind=kind_id, require_arches=req_arches)
        dist_file = img_path.parent / dist_name
        if dist_file.is_file() and dist_file.read_bytes() != blob:
            raise ValueError(f"Standalone {dist_file} differs from ESP {esp_path}")

    adm_files = sorted(p for p in esp_files if p.endswith(".ADM"))
    if adm_files != ["/ABANTO/DRIVERS.ADM"]:
        raise ValueError(f"Expected strictly one .ADM bundle (/ABANTO/DRIVERS.ADM), found {adm_files}")

    # Verify all 8 isolated Ring-3 device driver classes are embedded in /ABANTO/DRIVERS.ADM
    drv_blob = esp_files["/ABANTO/DRIVERS.ADM"]
    drv_ir_off, drv_ir_sz = struct.unpack_from("<QQ", drv_blob, 32 + 8)
    drv_ir = drv_blob[drv_ir_off : drv_ir_off + drv_ir_sz]
    drv_cls_count = struct.unpack_from("<H", drv_ir, 8)[0] if drv_ir[:4] == b"UIR0" else 0
    if drv_cls_count != len(UNIFIED_ADM8_CLASSES):
        raise ValueError(
            f"abanto-drivers.adm expected {len(UNIFIED_ADM8_CLASSES)} driver classes, got {drv_cls_count}"
        )

    return {
        "verified": True,
        "layout": "single-file-per-layer-auir-0xffff",
        "image_bytes": len(disk),
        "esp_clusters": esp_clusters,
        "esp_files": sorted(esp_files.keys()),
        "container_bytes": total_sz,
        "fatm_kernels_only": fatm_count,
        "unified_driver_bundle": "/ABANTO/DRIVERS.ADM",
        "driver_classes_in_bundle": drv_cls_count,
        "duplicate_arch_dirs": 0,
        "scattered_adm_files": 0,
        "arches_verified": 3,
    }


def main() -> int:
    default_universal = Path(__file__).resolve().parents[2]
    default_mono = default_universal.parent
    parser = argparse.ArgumentParser(description="Build & verify ABANTO Polyglot FATK+FATM & universal image")
    parser.add_argument("--universal-root", type=Path, default=default_universal)
    parser.add_argument("--out-img", type=Path, default=default_mono / "dist" / "abanto-universal.img")
    parser.add_argument("--out-akb", type=Path, default=None)
    parser.add_argument("--verify-only", action="store_true")
    args = parser.parse_args()

    out_akb = args.out_akb or (args.universal_root / "target" / "abanto-boot" / "abanto-kernel.akb")
    if args.verify_only:
        res = verify_universal_image(args.out_img, out_akb)
        print(json.dumps(res, indent=2))
        return 0

    manifest = build_universal_image(args.universal_root, args.out_img, out_akb)
    v = verify_universal_image(args.out_img, out_akb)
    manifest["verification"] = v
    print(json.dumps(manifest, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
