#!/usr/bin/env python3
"""ABANTO-KERNEL (AK) v9.0 — Full-Device 3-Arch QEMU Test Harness.

Boots the SAME unified `dist/abanto-universal.img` across all 3 architectures with:
  - 4-core SMP (`-smp 4`)
  - NVMe storage (`-device nvme`)
  - VirtIO-GPU display (`-device virtio-gpu-pci`)
  - USB xHCI + Keyboard + Tablet (`-device qemu-xhci -device usb-kbd -device usb-tablet`)
  - NIC (`e1000e` on x86_64 Q35; `virtio-net-pci` on AArch64/RISC-V 64 Virt)
  - Intel HDA audio (`-audiodev none,id=snd0 -device intel-hda -device hda-duplex,audiodev=snd0`)

And verifies live:
  - Firmware boot (OVMF BOOTX64.EFI / AAVMF BOOTAA64.EFI / OpenSBI Partition-2 extract)
  - `[ABANTO-KERNEL] bring-up arch=<arch>`
  - `[ABANTO-PCI] discovered=` (real hardware bus discovery)
  - `[ABANTO-FB]` framebuffer/headless report
  - `[ABANTO-4WAY-ISOLATION]` + `[ABANTO-QEMU-PASS]`
  - Non-halting live Ring-3 `abanto-os>` CLI over zero-copy SPSC InputRing
"""

from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path


X86_OVMF_PAIRS = [
    ("/usr/share/OVMF/OVMF_CODE_4M.fd", "/usr/share/OVMF/OVMF_VARS_4M.fd"),
    ("/usr/share/OVMF/OVMF_CODE.fd", "/usr/share/OVMF/OVMF_VARS.fd"),
    ("/usr/share/edk2/x64/OVMF_CODE.fd", "/usr/share/edk2/x64/OVMF_VARS.fd"),
]
X86_OVMF_SINGLE = [
    "/usr/share/ovmf/OVMF.fd",
    "/usr/share/OVMF/OVMF.fd",
    "/usr/share/qemu/OVMF.fd",
]
ARM64_AAVMF_SINGLE = [
    "/usr/share/qemu-efi-aarch64/QEMU_EFI.fd",
    "/usr/share/AAVMF/AAVMF_CODE.no-secboot.fd",
]
ARM64_AAVMF_PAIRS = [
    ("/usr/share/AAVMF/AAVMF_CODE.fd", "/usr/share/AAVMF/AAVMF_VARS.fd"),
    ("/usr/share/edk2/aarch64/QEMU_EFI-pflash.raw", "/usr/share/edk2/aarch64/vars-template-pflash.raw"),
]
OPENSBI_PATHS = [
    "/usr/lib/riscv64-linux-gnu/opensbi/generic/fw_dynamic.bin",
    "/usr/share/opensbi/lp64/generic/firmware/fw_dynamic.bin",
]

PASS_MARK = "[ABANTO-QEMU-PASS]"
PROMPT_MARK = "abanto-os> "


def _find_x86_fw() -> tuple[str | None, str | None]:
    for code, var in X86_OVMF_PAIRS:
        if os.path.isfile(code) and os.path.isfile(var):
            return code, var
    for single in X86_OVMF_SINGLE:
        if os.path.isfile(single):
            return single, None
    return None, None


def _find_arm64_fw() -> tuple[str | None, str | None]:
    for single in ARM64_AAVMF_SINGLE:
        if os.path.isfile(single):
            return single, None
    for code, var in ARM64_AAVMF_PAIRS:
        if os.path.isfile(code) and os.path.isfile(var):
            return code, var
    return None, None


def _find_opensbi() -> str | None:
    for p in OPENSBI_PATHS:
        if os.path.isfile(p):
            return p
    return None


def _extract_auir_native_slice(auir_bytes: bytes, target_arch_id: int) -> bytes:
    """Extracts the verified native ELF64 slice for `target_arch_id` from an AUIR (0xFFFF) file."""
    magic, ver, t_arch, _, _, _, sec_count, reserved, total_bytes, crc = struct.unpack_from(
        "<4sHHHHIIIII", auir_bytes, 0
    )
    if magic != b"AUIR" or ver != 1 or t_arch != 0xFFFF or reserved != 0:
        raise ValueError("Invalid AUIR (0xFFFF) header")
    for i in range(sec_count):
        e_off = 32 + i * 24
        aid, sk, _, s_off, s_sz = struct.unpack_from("<HHIQQ", auir_bytes, e_off)
        if aid == target_arch_id and sk == 2:
            return auir_bytes[s_off : s_off + s_sz]
    raise ValueError(f"AUIR container missing native slice for arch_id={target_arch_id}")


def _extract_arch_from_image(
    img_path: Path,
    target_arch_id: int,
    out_dir: Path,
    bui_mod: object,
) -> dict[str, Path]:
    """Extracts pure Ring-0 kernel from Partition 2 (`FATK`, AKB8-only) and host slices for
    OS/GUI/APP from the single universal `AUIR (0xFFFF)` files inside Partition 1 ESP."""
    disk = img_path.read_bytes()
    entries = disk[2 * 512 : 34 * 512]
    p1_start = struct.unpack_from("<Q", entries, 32)[0]
    p2_start, p2_end = struct.unpack_from("<QQ", entries, 128 + 32)
    p2 = disk[p2_start * 512 : (p2_end + 1) * 512]
    magic, _, _, _, fatm_off, _, total_sz, _ = struct.unpack_from("<4sHHIQQQI", p2, 0)
    if magic != b"FATK":
        raise ValueError("Partition 2 missing FATK signature")
    container = p2[:total_sz]
    count = struct.unpack_from("<H", container, fatm_off + 6)[0]
    out_dir.mkdir(parents=True, exist_ok=True)
    extracted: dict[str, Path] = {}
    for i in range(count):
        km, aid, _, off, sz, sha = struct.unpack_from("<4sHHQQ32s", container, fatm_off + 32 + i * 64)
        if km == b"AKB8" and aid == target_arch_id:
            blob = container[off : off + sz]
            if hashlib.sha256(blob).digest() != sha:
                raise ValueError(f"SHA-256 mismatch for FATK kernel entry {i}")
            dst = out_dir / "abanto-kernel.akb"
            dst.write_bytes(blob)
            extracted["abanto-kernel.akb"] = dst
            break
    if "abanto-kernel.akb" not in extracted:
        raise ValueError(f"Missing AKB8 kernel for arch_id={target_arch_id} in Partition 2")

    esp_files, _ = bui_mod._walk_fat32_esp(disk, p1_start)
    for esp_name, out_name in (
        ("/ABANTO/OS.AOS", "abanto-os.aos"),
        ("/ABANTO/GUI.AUI", "asutra-gui.aui"),
        ("/ABANTO/APP.AEP", "hello-world.aep"),
    ):
        auir_blob = esp_files.get(esp_name)
        if auir_blob is None:
            raise ValueError(f"Missing universal AUIR file on ESP: {esp_name}")
        native_slice = _extract_auir_native_slice(auir_blob, target_arch_id)
        dst = out_dir / out_name
        dst.write_bytes(native_slice)
        extracted[out_name] = dst
    return extracted


def _common_devices(img_path: Path, nic_model: str, nvme_bootindex: bool) -> list[str]:
    nvme_opts = "serial=ABANTO9,drive=abanto_nvme"
    if nvme_bootindex:
        nvme_opts += ",bootindex=1"
    return [
        "-drive", f"file={img_path},format=raw,if=none,id=abanto_nvme,readonly=on",
        "-device", f"nvme,{nvme_opts}",
        "-device", "virtio-gpu-pci",
        "-device", "qemu-xhci,id=xhci",
        "-device", "usb-kbd,bus=xhci.0",
        "-device", "usb-tablet,bus=xhci.0",
        "-device", f"{nic_model},netdev=n0",
        "-netdev", "user,id=n0",
        "-audiodev", "none,id=snd0",
        "-device", "intel-hda",
        "-device", "hda-duplex,audiodev=snd0",
    ]


def _run_case(
    arch: str,
    img_path: Path,
    log_path: Path,
    smp: int,
    timeout_s: float,
    bui_mod: object,
) -> tuple[bool, str]:
    log_path.parent.mkdir(parents=True, exist_ok=True)
    if log_path.exists():
        log_path.unlink()

    with tempfile.TemporaryDirectory(prefix=f"abanto-alldev-{arch}-") as tmpdir:
        tmp = Path(tmpdir)
        if arch == "x86_64":
            qemu = shutil.which("qemu-system-x86_64")
            if not qemu:
                return False, "qemu-system-x86_64 not found"
            code, var = _find_x86_fw()
            if not code:
                return False, "OVMF firmware not found (install package: ovmf)"
            cmd = [qemu, "-machine", "q35", "-cpu", "max", "-smp", str(smp), "-m", "512M"]
            if var:
                var_copy = tmp / "OVMF_VARS.fd"
                shutil.copyfile(var, var_copy)
                cmd += [
                    "-drive", f"if=pflash,format=raw,readonly=on,file={code}",
                    "-drive", f"if=pflash,format=raw,file={var_copy}",
                ]
            else:
                cmd += ["-bios", code]
            cmd += _common_devices(img_path, "e1000e", nvme_bootindex=True)
            cmd += ["-nographic", "-serial", "stdio", "-monitor", "none", "-no-reboot"]
        elif arch == "aarch64":
            qemu = shutil.which("qemu-system-aarch64")
            if not qemu:
                return False, "qemu-system-aarch64 not found"
            code, var = _find_arm64_fw()
            if not code:
                return False, "AAVMF/QEMU_EFI firmware not found (install package: qemu-efi-aarch64)"
            cmd = [qemu, "-machine", "virt", "-cpu", "cortex-a57", "-smp", str(smp), "-m", "512M"]
            if var:
                var_copy = tmp / "AAVMF_VARS.fd"
                shutil.copyfile(var, var_copy)
                cmd += [
                    "-drive", f"if=pflash,format=raw,readonly=on,file={code}",
                    "-drive", f"if=pflash,format=raw,file={var_copy}",
                ]
            else:
                cmd += ["-bios", code]
            cmd += _common_devices(img_path, "virtio-net-pci", nvme_bootindex=True)
            cmd += ["-nographic", "-serial", "stdio", "-monitor", "none", "-no-reboot"]
        elif arch == "riscv64":
            qemu = shutil.which("qemu-system-riscv64")
            if not qemu:
                return False, "qemu-system-riscv64 not found"
            opensbi = _find_opensbi()
            if not opensbi:
                return False, "OpenSBI fw_dynamic.bin not found (install package: opensbi)"
            rv_bins = _extract_arch_from_image(img_path, 3, tmp / "rv64", bui_mod)
            cmd = [
                qemu,
                "-machine", "virt",
                "-smp", str(smp),
                "-m", "512M",
                "-bios", opensbi,
                "-kernel", str(rv_bins["abanto-kernel.akb"]),
                "-device", f"loader,file={rv_bins['abanto-os.aos']},addr=0x82000000,force-raw=on",
                "-device", f"loader,file={rv_bins['asutra-gui.aui']},addr=0x82400000,force-raw=on",
                "-device", f"loader,file={rv_bins['hello-world.aep']},addr=0x82800000,force-raw=on",
            ]
            cmd += _common_devices(img_path, "virtio-net-pci", nvme_bootindex=False)
            cmd += ["-nographic", "-monitor", "none", "-no-reboot"]
        else:
            return False, f"Unsupported architecture: {arch}"

        print(f"  [all-dev] booting {arch} (smp={smp}, nvme, virtio-gpu, xhci+kbd+tablet, nic, hda) ...", flush=True)
        proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        chunks: list[bytes] = []
        err_chunks: list[bytes] = []
        lock = threading.Lock()

        def _pump(stream: object, dst: list[bytes]) -> None:
            read1 = getattr(stream, "read1", None) or getattr(stream, "read")
            while True:
                data = read1(4096)
                if not data:
                    break
                with lock:
                    dst.append(data)

        t_out = threading.Thread(target=_pump, args=(proc.stdout, chunks), daemon=True)
        t_err = threading.Thread(target=_pump, args=(proc.stderr, err_chunks), daemon=True)
        t_out.start()
        t_err.start()

        def _snapshot() -> str:
            with lock:
                return b"".join(chunks).decode("utf-8", errors="replace")

        def _send_and_expect(line: str, expected: str, deadline: float) -> bool:
            before_len = len(_snapshot())
            if proc.stdin is None or proc.poll() is not None:
                return False
            for byte in (line + "\r").encode("ascii"):
                if proc.poll() is not None:
                    return False
                proc.stdin.write(bytes([byte]))
                proc.stdin.flush()
                time.sleep(0.002)
            while time.monotonic() < deadline:
                tail = _snapshot()[before_len:]
                if expected in tail and PROMPT_MARK in tail:
                    return True
                if proc.poll() is not None:
                    return False
                time.sleep(0.05)
            return False

        deadline = time.monotonic() + timeout_s
        try:
            while time.monotonic() < deadline:
                snap = _snapshot()
                if PROMPT_MARK in snap and PASS_MARK in snap:
                    for cmd_line, expect_tok in [
                        ("help", "apm list"),
                        ("mkdir devtest", "OK mkdir abanto://devtest"),
                        ("sysinfo", "FLAG_BORROWED=true"),
                    ]:
                        if not _send_and_expect(cmd_line, expect_tok, deadline):
                            break
                    time.sleep(0.1)
                    break
                if proc.poll() is not None:
                    break
                time.sleep(0.1)
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=2)
            t_out.join(timeout=1.0)
            t_err.join(timeout=1.0)

        with lock:
            text = b"".join(chunks).decode("utf-8", errors="replace")
            stderr_tail = b"".join(err_chunks).decode("utf-8", errors="replace").strip()

        log_path.write_text(text, encoding="utf-8")
        print(f"=== [ALL-DEVICE SERIAL LOG] {arch} ({log_path}) ===")
        for line in text.splitlines():
            if "[ABANTO-" in line or "OK mkdir" in line or "FLAG_BORROWED=true" in line:
                print(f"  {line}")
        if not text.strip():
            print("  (empty serial log)")
        if stderr_tail:
            print(f"--- [QEMU STDERR] {arch} ---\n{stderr_tail}")

        required = [
            (f"kernel banner (arch={arch})", f"[ABANTO-KERNEL] bring-up arch={arch}"),
            ("framebuffer probe", "[ABANTO-FB]"),
            ("PCI/platform discovery", "[ABANTO-PCI] discovered="),
            ("4-way isolation", f"[ABANTO-4WAY-ISOLATION] ok arch={arch}"),
            (PASS_MARK, PASS_MARK),
            ("Ring-3 console prompt", PROMPT_MARK),
            ("mkdir output", "OK mkdir abanto://devtest"),
            ("sysinfo zero-copy", "FLAG_BORROWED=true"),
        ]
        if arch in ("x86_64", "riscv64"):
            required += [
                ("NVMe PCI device", "tag=nvme"),
                ("VirtIO-GPU PCI device", "tag=gpu"),
                ("xHCI USB controller", "tag=xhci"),
                ("NIC PCI device", "tag=net"),
                ("HDA Audio PCI device", "tag=audio"),
            ]
        missing = [label for label, needle in required if needle not in text]
        if not missing:
            return True, f"{arch} all-device QEMU + Ring-3 CLI passed (smp={smp})"
        return False, f"{arch} all-device QEMU missing: {', '.join(missing)}"


def main() -> int:
    default_universal = Path(__file__).resolve().parents[2]
    default_mono = default_universal.parent
    parser = argparse.ArgumentParser(description="All-device 3-arch QEMU test harness for dist/abanto-universal.img")
    parser.add_argument("--img", type=Path, default=default_mono / "dist" / "abanto-universal.img")
    parser.add_argument("--log-dir", type=Path, default=default_universal / "target" / "abanto-boot" / "serial")
    parser.add_argument("--arches", nargs="+", default=["x86_64", "aarch64", "riscv64"], choices=["x86_64", "aarch64", "riscv64"])
    parser.add_argument("--smp", type=int, default=4)
    parser.add_argument("--timeout", type=float, default=45.0)
    args = parser.parse_args()

    if not args.img.is_file():
        print(f"ERROR: Disk image not found: {args.img}", file=sys.stderr)
        return 1

    # Verify single universal FATK + AUIR (0xFFFF) layout & FAT32 compliance prior to QEMU boot.
    img_builder_dir = default_universal / "tools" / "image-builder"
    if str(img_builder_dir) not in sys.path:
        sys.path.insert(0, str(img_builder_dir))
    import build_universal_image  # type: ignore

    try:
        layout = build_universal_image.verify_universal_image(args.img)
        print(
            f"[PASS] universal layout verified: {layout['layout']} "
            f"(FAT32 clusters={layout['esp_clusters']}, "
            f"fatk_kernels={layout['fatm_kernels_only']}, "
            f"drivers_bundle={layout['unified_driver_bundle']} [{layout['driver_classes_in_bundle']} classes], "
            f"duplicate_arch_dirs={layout['duplicate_arch_dirs']}, "
            f"scattered_adm_files={layout['scattered_adm_files']})"
        )
    except Exception as exc:
        print(f"[FAIL] universal image layout check failed: {exc}", file=sys.stderr)
        return 1

    all_ok = True
    for arch in args.arches:
        log_path = args.log_dir / f"all-devices-{arch}.log"
        ok, msg = _run_case(arch, args.img, log_path, args.smp, args.timeout, build_universal_image)
        print(f"[{'PASS' if ok else 'FAIL'}] {msg}")
        if not ok:
            all_ok = False
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
