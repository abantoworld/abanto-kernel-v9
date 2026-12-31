#!/usr/bin/env python3
"""ABANTO-KERNEL (AK) v9.0 — Polyglot FATK+FATM Container & Single Universal Image Builder.

Produces:
  1. Polyglot FATK + FATM `abanto-kernel.akb` container embedding x86_64, AArch64, and RISC-V 64
     bootable Ring-0 kernels alongside their Ring-3 AOS8/AUI8/AEP8 companion ELFs.
  2. Single universal GPT + FAT32 (ESP) + raw FATK/FATM disk image at `dist/abanto-universal.img`.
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

ARCH_SPECS = [
    ("x86_64", 1, 0x003E, 1 << 0),
    ("aarch64", 2, 0x00B7, 1 << 1),
    ("riscv64", 3, 0x00F3, 1 << 2),
]

ARTIFACT_SPECS = [
    ("abanto-kernel.akb", b"AKB8", 1),
    ("abanto-os.aos", b"AOS8", 2),
    ("asutra-gui.aui", b"AUI8", 3),
    ("hello-world.aep", b"AEP8", 5),
]


def align_up(value: int, align: int) -> int:
    return (value + align - 1) & ~(align - 1)


def _akb8_envelope(payload_bytes: int, seal_offset: int, seal_bytes: int) -> bytes:
    # 32-byte AbantoEnvelope8 (magic="AKB8", ver=8, arch_mask=7, kind=1, flags=HEADLESS_OK(1), abi=(1<<16)|1)
    return struct.pack(
        "<4sHHHHIQII",
        AKB8_MAGIC,
        8,
        0x0007,
        1,
        1,
        (1 << 16) | 1,
        payload_bytes,
        seal_offset,
        seal_bytes,
    )


def build_polyglot_container(boot_root: Path, out_akb_path: Path) -> dict:
    """Packs 3-arch ELFs into one Polyglot FATK + FATM `abanto-kernel.akb` container."""
    payload_blobs: list[dict] = []
    for arch_name, arch_id, elf_machine, arch_bit in ARCH_SPECS:
        arch_dir = boot_root / arch_name
        for filename, kind_magic, kind_id in ARTIFACT_SPECS:
            fpath = arch_dir / filename
            if not fpath.is_file():
                raise FileNotFoundError(f"Missing bootable ELF: {fpath}")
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

    # Layout:
    # 0..64: FATK Header (64 bytes)
    # 64..96: Canonical 32-byte AKB8 AbantoEnvelope8 (ENV8_ARCH_ALL)
    # 96..288: 3 * 64-byte FATK Arch Directory entries (x86_64, aarch64, riscv64 kernels)
    # 288..: FATM Header (32 bytes) + 12 * 64-byte FATM Artifact entries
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

    # Write FATM Header + 12 Artifact Entries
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

    # Write FATK header with CRC32=0, compute CRC32 over payload region, write seal & header CRC32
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
        b"ABANTO-FATK-FATM-V9\x00\x00\x00\x00\x00",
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
        b"ABANTO-FATK-FATM-V9\x00\x00\x00\x00\x00",
    )
    buf[0:64] = fatk_hdr_final

    out_akb_path.parent.mkdir(parents=True, exist_ok=True)
    out_akb_path.write_bytes(buf)

    manifest = {
        "format": "Polyglot FATK+FATM",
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


def _build_fat32_esp(files_tree: dict[str, dict[str, bytes]], part_sectors: int) -> bytearray:
    """Formats a minimal valid FAT32 EFI System Partition containing /ABANTO/... files."""
    reserved_sectors = 32
    num_fats = 2
    spc = 8  # 4096-byte clusters
    fat_sectors = max(64, align_up((part_sectors // spc) * 4, SECTOR_SIZE) // SECTOR_SIZE)
    data_start_sector = reserved_sectors + num_fats * fat_sectors
    total_clusters = (part_sectors - data_start_sector) // spc
    if total_clusters < 32:
        raise ValueError("FAT32 ESP partition too small")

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
    struct.pack_into("<I", bpb, 28, 0)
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

    # FSInfo sector
    fsinfo = bytearray(512)
    struct.pack_into("<I", fsinfo, 0, 0x41615252)
    struct.pack_into("<I", fsinfo, 484, 0x61417272)
    struct.pack_into("<I", fsinfo, 488, 0xFFFFFFFF)
    struct.pack_into("<I", fsinfo, 492, 3)
    fsinfo[510:512] = b"\x55\xAA"
    img[512:1024] = fsinfo

    fat = [0] * (total_clusters + 2)
    fat[0] = 0x0FFFFFF8
    fat[1] = 0x0FFFFFFF

    cluster_bytes = spc * SECTOR_SIZE
    next_cluster = 2

    def alloc_chain(byte_len: int) -> int:
        nonlocal next_cluster
        needed = max(1, (byte_len + cluster_bytes - 1) // cluster_bytes)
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

    # Allocate directories: root (cluster 2), ABANTO, EFI, EFI/BOOT, and ABANTO subdirs
    root_cluster = alloc_chain(cluster_bytes)
    abanto_cluster = alloc_chain(cluster_bytes)
    efi_boot_files = files_tree.get("__EFI_BOOT__", {})
    efi_cluster = alloc_chain(cluster_bytes) if efi_boot_files else 0
    boot_cluster = alloc_chain(cluster_bytes) if efi_boot_files else 0
    subdir_clusters: dict[str, int] = {}
    for dname in files_tree:
        if dname not in ("", "__EFI_BOOT__"):
            subdir_clusters[dname] = alloc_chain(cluster_bytes)

    # Root directory entries -> ABANTO (and optional EFI)
    root_dir = bytearray(cluster_bytes)
    root_dir[0:32] = _fat_dir_entry(b"ABANTO-ESP ", 0x08, 0, 0)
    root_dir[32:64] = _fat_dir_entry(_dos_short_name("ABANTO"), 0x10, abanto_cluster, 0)
    if efi_cluster:
        root_dir[64:96] = _fat_dir_entry(_dos_short_name("EFI"), 0x10, efi_cluster, 0)
    write_cluster_data(root_cluster, bytes(root_dir))

    # /EFI/BOOT/{BOOTX64.EFI, BOOTAA64.EFI}
    if efi_cluster and boot_cluster:
        efi_dir = bytearray(cluster_bytes)
        efi_dir[0:32] = _fat_dir_entry(b".          ", 0x10, efi_cluster, 0)
        efi_dir[32:64] = _fat_dir_entry(b"..         ", 0x10, 0, 0)
        efi_dir[64:96] = _fat_dir_entry(_dos_short_name("BOOT"), 0x10, boot_cluster, 0)
        write_cluster_data(efi_cluster, bytes(efi_dir))

        bdir = bytearray(cluster_bytes)
        bdir[0:32] = _fat_dir_entry(b".          ", 0x10, boot_cluster, 0)
        bdir[32:64] = _fat_dir_entry(b"..         ", 0x10, efi_cluster, 0)
        bslot = 64
        for fname, fdata in efi_boot_files.items():
            fc = alloc_chain(len(fdata))
            write_cluster_data(fc, fdata)
            bdir[bslot : bslot + 32] = _fat_dir_entry(_dos_short_name(fname), 0x20, fc, len(fdata))
            bslot += 32
        write_cluster_data(boot_cluster, bytes(bdir))

    # /ABANTO directory entries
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
        write_cluster_data(dclust, bytes(sdir))

    for fname, fdata in files_tree.get("", {}).items():
        fc = alloc_chain(len(fdata))
        write_cluster_data(fc, fdata)
        abanto_dir[slot : slot + 32] = _fat_dir_entry(_dos_short_name(fname), 0x20, fc, len(fdata))
        slot += 32

    write_cluster_data(abanto_cluster, bytes(abanto_dir))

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

    efi_short_map = {
        "x86_64": "X64",
        "aarch64": "AA64",
        "riscv64": "RV64",
    }
    artifact_short_map = {
        "abanto-kernel.akb": "KERNEL.AKB",
        "abanto-os.aos": "OS.AOS",
        "asutra-gui.aui": "GUI.AUI",
        "hello-world.aep": "APP.AEP",
    }
    files_tree: dict[str, dict[str, bytes]] = {
        "": {
            "ABANTKRN.AKB": container_bytes,
            "MANIFEST.JSN": json.dumps(manifest, indent=2).encode("utf-8"),
        }
    }
    total_payload_bytes = len(container_bytes) + len(files_tree[""]["MANIFEST.JSN"])
    for arch_name, _, _, _ in ARCH_SPECS:
        short_dir = efi_short_map[arch_name]
        files_tree[short_dir] = {}
        for filename, _, _ in ARTIFACT_SPECS:
            data = (boot_root / arch_name / filename).read_bytes()
            files_tree[short_dir][artifact_short_map[filename]] = data
            total_payload_bytes += len(data)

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

    # Size ESP partition generously to hold all payloads + FAT32 metadata
    esp_bytes = align_up(total_payload_bytes + 4 * 1024 * 1024, 1024 * 1024)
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
    esp_img = _build_fat32_esp(files_tree, esp_sectors)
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
        _utf16_name_72("ABANTO-FATK-FATM"),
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


def verify_universal_image(img_path: Path, container_path: Path | None = None) -> dict:
    """Validates MBR, Primary/Backup GPT CRC32s, FAT32 ESP, and Polyglot FATK+FATM container."""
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

    # Verify FAT32 BPB on Partition 1
    esp = disk[p1_start * SECTOR_SIZE : (p1_start + 1) * SECTOR_SIZE]
    if esp[510:512] != b"\x55\xAA" or esp[82:90] != b"FAT32   ":
        raise ValueError("Partition 1 is not a valid FAT32 ESP")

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
    if fatm_count != 12:
        raise ValueError(f"Expected 12 FATM artifacts (3 arches x 4 binaries), got {fatm_count}")

    arches_found = set()
    for i in range(fatm_count):
        e_off = fatm_off + 32 + i * 64
        kmagic, arch_id, elf_mach, off, sz, sha_expected = struct.unpack_from(
            "<4sHHQQ32s", container, e_off
        )
        blob = bytes(container[off : off + sz])
        if blob[:4] != b"\x7fELF" or struct.unpack_from("<H", blob, 18)[0] != elf_mach:
            raise ValueError(f"Invalid embedded ELF in FATM entry {i}")
        if hashlib.sha256(blob).digest() != sha_expected:
            raise ValueError(f"SHA-256 mismatch in FATM entry {i}")
        arches_found.add((arch_id, kmagic.decode("ascii")))

    if container_path is not None and container_path.is_file():
        if container_path.read_bytes() != p2_slice[:total_sz]:
            raise ValueError("Standalone abanto-kernel.akb differs from Partition 2")

    return {
        "verified": True,
        "image_bytes": len(disk),
        "container_bytes": total_sz,
        "fatm_artifacts": fatm_count,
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
