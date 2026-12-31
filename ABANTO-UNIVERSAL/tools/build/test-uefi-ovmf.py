#!/usr/bin/env python3
"""ABANTO-KERNEL (AK) v9.0 — Live OVMF / AAVMF UEFI Boot & Interactive CLI Verifier.

Boots `dist/abanto-universal.img` directly through real UEFI firmware (no `-kernel`,
no `-device loader`) to prove the full end-to-end fast-boot and interactive Ring-3 CLI chain:

  UEFI Firmware (OVMF / AAVMF)
    -> GPT + FAT32 ESP (>= 65,525 clusters) -> /EFI/BOOT/{BOOTX64.EFI, BOOTAA64.EFI}
    -> /BOOT/ABANTKRN.AKB (pure FATK) + /ABANTO/{OS.AOS, GUI.AUI, DRIVERS.ADM, APP.AEP} (AUIR 0xFFFF)
    -> W^X ELF64 validation + ExitBootServices + 64B desc / 32B ABBT handoff
    -> abanto_kernel_entry -> [ABANTO-QEMU-PASS]
    -> Ring-3 abanto-os.aos interactive ABANTO-CLI (`abanto-os> `) over zero-copy SPSC InputRing
"""

from __future__ import annotations

import argparse
import os
import shutil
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

PASS_MARK = "[ABANTO-QEMU-PASS]"
PROMPT_MARK = "abanto-os> "
UEFI_ERR_MARKS = [
    "[ABANTO-UEFI] FS error",
    "[ABANTO-UEFI] kernel invalid",
    "[ABANTO-UEFI] ExitBootServices",
]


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


def _run_uefi_case(
    arch: str,
    img_path: Path,
    log_path: Path,
    timeout_s: float,
) -> tuple[bool, str]:
    log_path.parent.mkdir(parents=True, exist_ok=True)
    if log_path.exists():
        log_path.unlink()

    with tempfile.TemporaryDirectory(prefix=f"abanto-uefi-{arch}-") as tmpdir:
        tmp = Path(tmpdir)
        if arch == "x86_64":
            qemu = shutil.which("qemu-system-x86_64")
            if not qemu:
                return False, "qemu-system-x86_64 not found"
            code, var = _find_x86_fw()
            if not code:
                return False, "OVMF firmware not found (install package: ovmf)"
            cmd = [
                qemu,
                "-machine", "q35",
                "-cpu", "max",
                "-m", "512M",
            ]
            if var:
                var_copy = tmp / "OVMF_VARS.fd"
                shutil.copyfile(var, var_copy)
                cmd += [
                    "-drive", f"if=pflash,format=raw,readonly=on,file={code}",
                    "-drive", f"if=pflash,format=raw,file={var_copy}",
                ]
            else:
                cmd += ["-bios", code]
            cmd += [
                "-drive", f"file={img_path},format=raw,if=virtio,readonly=on",
                "-nographic",
                "-serial", "stdio",
                "-monitor", "none",
                "-no-reboot",
            ]
        elif arch == "aarch64":
            qemu = shutil.which("qemu-system-aarch64")
            if not qemu:
                return False, "qemu-system-aarch64 not found"
            code, var = _find_arm64_fw()
            if not code:
                return False, "AAVMF/QEMU_EFI firmware not found (install package: qemu-efi-aarch64)"
            cmd = [
                qemu,
                "-machine", "virt",
                "-cpu", "cortex-a57",
                "-m", "512M",
            ]
            if var:
                var_copy = tmp / "AAVMF_VARS.fd"
                shutil.copyfile(var, var_copy)
                cmd += [
                    "-drive", f"if=pflash,format=raw,readonly=on,file={code}",
                    "-drive", f"if=pflash,format=raw,file={var_copy}",
                ]
            else:
                cmd += ["-bios", code]
            cmd += [
                "-drive", f"file={img_path},format=raw,if=virtio,readonly=on",
                "-nographic",
                "-serial", "stdio",
                "-monitor", "none",
                "-no-reboot",
            ]
        else:
            return False, f"Unsupported UEFI test arch: {arch}"

        print(f"  [uefi] launching {arch} ({os.path.basename(code)}) ...", flush=True)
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
                    cli_checks = [
                        ("help", "apm list"),
                        ("mkdir uefi-dir", "OK mkdir abanto://uefi-dir"),
                        ("write abanto://u.txt ok-uefi", "OK write abanto://u.txt"),
                        ("cat abanto://u.txt", "ok-uefi"),
                        ("apm list", "abantofs.adm"),
                        ("sysinfo", "FLAG_BORROWED=true"),
                    ]
                    for cmd_line, expect_tok in cli_checks:
                        if not _send_and_expect(cmd_line, expect_tok, deadline):
                            break
                    time.sleep(0.1)
                    break
                if any(err in snap for err in UEFI_ERR_MARKS):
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

        print(f"=== [UEFI SERIAL LOG] {arch} ({log_path}) ===")
        for line in text.splitlines():
            print(f"  {line}")
        if not text.strip():
            print("  (empty serial log)")
        if stderr_tail:
            print(f"--- [QEMU STDERR] {arch} ---\n{stderr_tail}")

        required = [
            ("UEFI banner", "[ABANTO-UEFI] v9.0 fast-boot"),
            (f"kernel banner (arch={arch})", f"[ABANTO-KERNEL] bring-up arch={arch}"),
            (PASS_MARK, PASS_MARK),
            ("Ring-3 console prompt", PROMPT_MARK),
            ("mkdir output", "OK mkdir abanto://uefi-dir"),
            ("cat output", "ok-uefi"),
            ("apm output", "abantofs.adm"),
            ("sysinfo zero-copy", "FLAG_BORROWED=true"),
        ]
        missing = [label for label, needle in required if needle not in text]
        if not missing:
            return True, f"{arch} UEFI live boot + Ring-3 ABANTO-CLI passed (OVMF/AAVMF -> EFI -> AKB8 -> AOS8 CLI)"

        return False, f"{arch} UEFI boot missing: {', '.join(missing)}"


def main() -> int:
    default_universal = Path(__file__).resolve().parents[2]
    default_mono = default_universal.parent
    parser = argparse.ArgumentParser(description="Live OVMF/AAVMF UEFI boot + interactive CLI test for dist/abanto-universal.img")
    parser.add_argument("--img", type=Path, default=default_mono / "dist" / "abanto-universal.img")
    parser.add_argument("--log-dir", type=Path, default=default_universal / "target" / "abanto-boot" / "serial")
    parser.add_argument("--arches", nargs="+", default=["x86_64", "aarch64"], choices=["x86_64", "aarch64"])
    parser.add_argument("--timeout", type=float, default=45.0)
    args = parser.parse_args()

    if not args.img.is_file():
        print(f"ERROR: Disk image not found: {args.img}", file=sys.stderr)
        return 1

    all_ok = True
    for arch in args.arches:
        log_path = args.log_dir / f"uefi-{arch}.log"
        ok, msg = _run_uefi_case(arch, args.img, log_path, args.timeout)
        tag = "PASS" if ok else "FAIL"
        print(f"[{tag}] {msg}")
        if not ok:
            all_ok = False

    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
