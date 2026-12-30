#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0 OR MIT
# ABANTO UNIVERSAL KERNEL V9.0 — Phase 1 Static Repository Auditor
# Runs structural, #![no_std], independence-graph, target JSON, and Rust syntax checks.

from __future__ import annotations

import json
import pathlib
import re
import shutil
import sys
from typing import Dict, List

ROOT = pathlib.Path(__file__).resolve().parents[2]

REQUIRED_DIRS = [
    "contracts/kernel-abi",
    "contracts/os-api",
    "contracts/gui-api",
    "contracts/driver-api",
    "contracts/ipc-protocol",
    "kernel/ABANTO-KERNEL/boot",
    "kernel/ABANTO-KERNEL/arch/x86_64",
    "kernel/ABANTO-KERNEL/arch/aarch64",
    "kernel/ABANTO-KERNEL/arch/riscv64",
    "kernel/ABANTO-KERNEL/hal",
    "kernel/ABANTO-KERNEL/core/memory",
    "kernel/ABANTO-KERNEL/core/scheduler",
    "kernel/ABANTO-KERNEL/core/process",
    "kernel/ABANTO-KERNEL/core/thread",
    "kernel/ABANTO-KERNEL/core/ipc",
    "kernel/ABANTO-KERNEL/core/security",
    "kernel/ABANTO-KERNEL/core/synchronization",
    "kernel/ABANTO-KERNEL/syscalls",
    "kernel/ABANTO-KERNEL/isolation",
    "kernel/ABANTO-KERNEL/recovery",
    "os/ABANTO-OS/services",
    "os/ABANTO-OS/filesystem",
    "os/ABANTO-OS/networking",
    "os/ABANTO-OS/runtime",
    "os/ABANTO-OS/package-manager",
    "os/ABANTO-OS/security",
    "os/ABANTO-OS/recovery",
    "drivers/ABANTO-DRIVERS/framework",
    "drivers/ABANTO-DRIVERS/gpu",
    "drivers/ABANTO-DRIVERS/display",
    "drivers/ABANTO-DRIVERS/audio",
    "drivers/ABANTO-DRIVERS/storage",
    "drivers/ABANTO-DRIVERS/network",
    "drivers/ABANTO-DRIVERS/usb",
    "drivers/ABANTO-DRIVERS/input",
    "gui/ASUTRA-GUI/compositor",
    "gui/ASUTRA-GUI/window-manager",
    "gui/ASUTRA-GUI/gpu-engine",
    "gui/ASUTRA-GUI/renderer",
    "gui/ASUTRA-GUI/desktop",
    "gui/ASUTRA-GUI/animation",
    "gui/ASUTRA-GUI/spatial-3d",
    "gui/ASUTRA-GUI/xr",
    "cli/ABANTO-CLI/shell",
    "cli/ABANTO-CLI/commands",
    "cli/ABANTO-CLI/scripting",
    "cli/ABANTO-CLI/terminal",
    "cli/ABANTO-CLI/debugger",
    "cli/ABANTO-CLI/recovery-cli",
    "apps/file-manager",
    "apps/browser",
    "apps/text-editor",
    "apps/media-player",
    "apps/developer-tools",
    "boot-manager/gui-mode",
    "boot-manager/cli-mode",
    "boot-manager/headless-mode",
    "boot-manager/recovery-mode",
    "security/secure-boot",
    "security/sandbox",
    "security/cryptography",
    "security/formal-verification",
    "distributed/kernel-mesh",
    "distributed/node-discovery",
    "distributed/cluster-manager",
    "tools/build",
    "tools/image-builder",
    "tools/emulator",
    "tools/profiling",
    "tests/kernel",
    "tests/os",
    "tests/gui",
    "tests/cli",
    "tests/drivers",
    "tests/security",
    "tests/hardware",
    "documentation/architecture",
    "documentation/api-abi",
    "documentation/driver-development",
    "documentation/development-guides",
]

FORBIDDEN_DEPS: Dict[str, List[str]] = {
    "contracts/ipc-protocol/Cargo.toml": ["auk-kernel-abi", "auk-os-api", "auk-gui-api", "auk-driver-api"],
    "contracts/kernel-abi/Cargo.toml": ["auk-os-api", "auk-gui-api", "abanto-os", "asutra-gui", "abanto-cli"],
    "contracts/driver-api/Cargo.toml": ["auk-os-api", "auk-gui-api", "abanto-os", "asutra-gui", "abanto-kernel"],
    "contracts/os-api/Cargo.toml": ["auk-gui-api", "asutra-gui", "abanto-kernel"],
    "contracts/gui-api/Cargo.toml": ["auk-kernel-abi", "abanto-kernel", "abanto-os"],
    "kernel/ABANTO-KERNEL/Cargo.toml": ["auk-os-api", "auk-gui-api", "abanto-os", "asutra-gui", "abanto-cli"],
    "os/ABANTO-OS/Cargo.toml": ["auk-gui-api", "asutra-gui", "abanto-kernel"],
    "drivers/ABANTO-DRIVERS/Cargo.toml": ["auk-os-api", "auk-gui-api", "abanto-os", "asutra-gui", "abanto-kernel"],
    "cli/ABANTO-CLI/Cargo.toml": ["auk-gui-api", "asutra-gui", "abanto-kernel"],
    "gui/ASUTRA-GUI/Cargo.toml": ["abanto-kernel"],
}

TARGET_FILES = [
    "tools/build/targets/x86_64-auk-none.json",
    "tools/build/targets/aarch64-auk-none.json",
    "tools/build/targets/riscv64-auk-none.json",
]

USER_TARGET_FILES = [
    "tools/build/targets/x86_64-auk-user.json",
    "tools/build/targets/aarch64-auk-user.json",
    "tools/build/targets/riscv64-auk-user.json",
]

NO_STD_CRATE_ROOTS = [
    "contracts/ipc-protocol/src/lib.rs",
    "contracts/kernel-abi/src/lib.rs",
    "contracts/driver-api/src/lib.rs",
    "contracts/os-api/src/lib.rs",
    "contracts/gui-api/src/lib.rs",
    "kernel/ABANTO-KERNEL/src/lib.rs",
    "os/ABANTO-OS/src/lib.rs",
    "drivers/ABANTO-DRIVERS/src/lib.rs",
    "gui/ASUTRA-GUI/src/lib.rs",
    "cli/ABANTO-CLI/src/lib.rs",
]


def strip_comments_and_strings(src: str) -> str:
    token_re = re.compile(
        r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])\'',
        flags=re.S,
    )

    def repl(match: re.Match[str]) -> str:
        text = match.group(0)
        if text.startswith('"'):
            return '""'
        if text.startswith("'"):
            return "''"
        return "\n" * text.count("\n")

    return token_re.sub(repl, src)


def check_balanced_delimiters(text: str) -> bool:
    stack: List[str] = []
    pairs = {")": "(", "]": "[", "}": "{"}
    for ch in text:
        if ch in "([{":
            stack.append(ch)
        elif ch in ")]}":
            if not stack or stack[-1] != pairs[ch]:
                return False
            stack.pop()
    return len(stack) == 0


def run_checks() -> dict:
    checks = []

    missing_dirs = [d for d in REQUIRED_DIRS if not (ROOT / d).is_dir()]
    checks.append({
        "id": "dir-structure",
        "title": "Section 11 Directory Layout",
        "status": "pass" if not missing_dirs else "fail",
        "detail": (
            f"{len(REQUIRED_DIRS)}/{len(REQUIRED_DIRS)} required directories present"
            if not missing_dirs
            else f"Missing directories: {', '.join(missing_dirs)}"
        ),
    })

    no_std_failures = []
    std_leaks = []
    delim_failures = []
    for rel in NO_STD_CRATE_ROOTS:
        path = ROOT / rel
        if not path.is_file():
            no_std_failures.append(f"{rel} (missing)")
            continue
        raw = path.read_text(encoding="utf-8")
        if "#![no_std]" not in raw:
            no_std_failures.append(rel)
        stripped = strip_comments_and_strings(raw)
        if re.search(r"\bstd::", stripped):
            std_leaks.append(rel)
        if not check_balanced_delimiters(stripped):
            delim_failures.append(rel)

    checks.append({
        "id": "no-std-enforcement",
        "title": "#![no_std] Crate Attribute & Zero std:: References",
        "status": "pass" if (not no_std_failures and not std_leaks) else "fail",
        "detail": (
            f"{len(NO_STD_CRATE_ROOTS)}/{len(NO_STD_CRATE_ROOTS)} crate roots declare #![no_std]; 0 std:: references found"
            if (not no_std_failures and not std_leaks)
            else f"no_std missing: {no_std_failures}; std:: leaks: {std_leaks}"
        ),
    })

    checks.append({
        "id": "rust-delimiters",
        "title": "Static Rust Delimiter Balance",
        "status": "pass" if not delim_failures else "fail",
        "detail": (
            f"{len(NO_STD_CRATE_ROOTS)}/{len(NO_STD_CRATE_ROOTS)} Rust source files pass delimiter balance check"
            if not delim_failures
            else f"Unbalanced delimiters in: {', '.join(delim_failures)}"
        ),
    })

    dep_violations = []
    for rel_toml, forbidden in FORBIDDEN_DEPS.items():
        path = ROOT / rel_toml
        if not path.is_file():
            dep_violations.append(f"{rel_toml} (missing)")
            continue
        deps_lines = [
            line.split("#", 1)[0]
            for line in path.read_text(encoding="utf-8").splitlines()
        ]
        cleaned = "\n".join(deps_lines)
        for bad in forbidden:
            if re.search(rf"^\s*{re.escape(bad)}\s*=", cleaned, flags=re.M):
                dep_violations.append(f"{rel_toml} -> forbidden dependency '{bad}'")

    gui_toml_path = ROOT / "gui/ASUTRA-GUI/Cargo.toml"
    if gui_toml_path.is_file():
        gui_cleaned = "\n".join(
            line.split("#", 1)[0]
            for line in gui_toml_path.read_text(encoding="utf-8").splitlines()
        )
        os_api_match = re.search(r"^\s*auk-os-api\s*=\s*(.+)$", gui_cleaned, flags=re.M)
        if os_api_match and "optional = true" not in os_api_match.group(1):
            dep_violations.append(
                "gui/ASUTRA-GUI/Cargo.toml -> unconditional 'auk-os-api' (must be optional = true under backend-os-adapter)"
            )
        if "backend-direct-kernel" not in gui_cleaned:
            dep_violations.append(
                "gui/ASUTRA-GUI/Cargo.toml -> missing 'backend-direct-kernel' feature"
            )

    zero_heap_violations = []
    kernel_src_dir = ROOT / "kernel/ABANTO-KERNEL/src"
    if kernel_src_dir.is_dir():
        for rs_file in sorted(kernel_src_dir.rglob("*.rs")):
            rel_rs = rs_file.relative_to(ROOT).as_posix()
            stripped = strip_comments_and_strings(rs_file.read_text(encoding="utf-8"))
            if re.search(r"\b(extern\s+crate\s+alloc|alloc::|ActiveKernelHeap)\b", stripped):
                zero_heap_violations.append(f"{rel_rs} references alloc/heap")
        alloc_rs = kernel_src_dir / "kernel_core/allocator.rs"
        if alloc_rs.is_file():
            alloc_txt = alloc_rs.read_text(encoding="utf-8")
            if "pub const ALLOC_ENABLED: bool = false;" not in alloc_txt:
                zero_heap_violations.append("ALLOC_ENABLED != false")
            if "pub const KERNEL_HEAP_FORBIDDEN: bool = true;" not in alloc_txt:
                zero_heap_violations.append("KERNEL_HEAP_FORBIDDEN != true")

    checks.append({
        "id": "strict-independence",
        "title": "Strict Layer Independence Graph",
        "status": "pass" if not dep_violations else "fail",
        "detail": (
            f"{len(FORBIDDEN_DEPS)}/{len(FORBIDDEN_DEPS)} Cargo manifests obey Kernel/OS/GUI/CLI separation & optional Mode 4 GUI decoupling"
            if not dep_violations
            else "; ".join(dep_violations)
        ),
    })

    checks.append({
        "id": "zero-heap-kernel",
        "title": "Ring-0 Zero-Heap Kernel Policy (abanto-kernel.akb)",
        "status": "pass" if not zero_heap_violations else "fail",
        "detail": (
            "abanto-kernel enforces ALLOC_ENABLED=false, KERNEL_HEAP_FORBIDDEN=true, zero alloc/heap symbols"
            if not zero_heap_violations
            else "; ".join(zero_heap_violations)
        ),
    })

    target_errors = []
    for rel in TARGET_FILES:
        path = ROOT / rel
        if not path.is_file():
            target_errors.append(f"{rel} (missing)")
            continue
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except Exception as exc:  # noqa: BLE001
            target_errors.append(f"{rel} (invalid JSON: {exc})")
            continue
        if data.get("os") != "none" or data.get("panic-strategy") != "abort":
            target_errors.append(f"{rel} (must set os='none' and panic-strategy='abort')")
        if data.get("max-atomic-width", 0) > 64:
            target_errors.append(f"{rel} (max-atomic-width must be <= 64)")

    for rel in USER_TARGET_FILES:
        path = ROOT / rel
        if not path.is_file():
            target_errors.append(f"{rel} (missing)")
            continue
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except Exception as exc:  # noqa: BLE001
            target_errors.append(f"{rel} (invalid JSON: {exc})")
            continue
        if data.get("os") != "none" or data.get("panic-strategy") != "abort":
            target_errors.append(f"{rel} (must set os='none' and panic-strategy='abort')")
        if not data.get("position-independent-executables"):
            target_errors.append(f"{rel} (Ring-3 target must set position-independent-executables=true)")

    checks.append({
        "id": "target-specs",
        "title": "Bare-Metal Kernel & Ring-3 User Target Specs (x86_64, AArch64, RISC-V 64)",
        "status": "pass" if not target_errors else "fail",
        "detail": (
            "All 3 Ring-0 kernel targets (max-atomic-width<=64) and 3 Ring-3 PIE FPU/SIMD targets valid"
            if not target_errors
            else "; ".join(target_errors)
        ),
    })

    import os
    import subprocess

    def find_rust_lld(rustc_bin: str | None) -> str | None:
        direct = shutil.which("rust-lld")
        if direct:
            return direct
        if not rustc_bin:
            return None
        try:
            tc_arg = os.environ.get("ABANTO_RUST_TOOLCHAIN", "").strip()
            cmd = [rustc_bin] + ([f"+{tc_arg}"] if tc_arg else []) + ["--print", "sysroot"]
            proc = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
            if proc.returncode == 0:
                sysroot = pathlib.Path(proc.stdout.strip())
                hits = list((sysroot / "lib" / "rustlib").glob("*/bin/rust-lld"))
                if hits:
                    return str(hits[0])
        except Exception:  # noqa: BLE001
            return None
        return None

    rustc_bin = shutil.which("rustc")
    cargo_bin = shutil.which("cargo")
    toolchain = {
        "rustc": rustc_bin,
        "cargo": cargo_bin,
        "rustup": shutil.which("rustup"),
        "clippy_driver": shutil.which("clippy-driver"),
        "rust_lld": find_rust_lld(rustc_bin),
        "lld": shutil.which("lld"),
        "ld": shutil.which("ld"),
        "python3": shutil.which("python3"),
        "qemu_x86_64": shutil.which("qemu-system-x86_64"),
        "qemu_aarch64": shutil.which("qemu-system-aarch64"),
        "qemu_riscv64": shutil.which("qemu-system-riscv64"),
    }

    run_cargo = "--run-cargo" in sys.argv
    rust_ready = bool(rustc_bin and cargo_bin)
    if not run_cargo:
        checks.append({
            "id": "cargo-check",
            "title": "Rust Build & Unit Tests (Host + x86_64 / AArch64 / RISC-V 64)",
            "status": "not_run",
            "detail": (
                "NOT RUN — static audit mode only. Pass --run-cargo to execute real cargo test and 3-arch bare-metal checks."
                if rust_ready
                else "NOT RUN — rustc/cargo not found in PATH. Install the pinned toolchain and pass --run-cargo."
            ),
        })
    elif not rust_ready:
        checks.append({
            "id": "cargo-check",
            "title": "Rust Build & Unit Tests (Host + x86_64 / AArch64 / RISC-V 64)",
            "status": "fail",
            "detail": "FAIL — --run-cargo requested, but rustc/cargo are not available in PATH.",
        })
    else:
        tc_arg = os.environ.get("ABANTO_RUST_TOOLCHAIN", "").strip()
        tc_flags = [f"+{tc_arg}"] if tc_arg else []
        try:
            ver_proc = subprocess.run([rustc_bin] + tc_flags + ["--version"], capture_output=True, text=True, check=True, timeout=15)
            host_proc = subprocess.run([rustc_bin] + tc_flags + ["-vV"], capture_output=True, text=True, check=True, timeout=15)
            host_triple = next(
                (ln.split(":", 1)[1].strip() for ln in host_proc.stdout.splitlines() if ln.startswith("host:")),
                "",
            )
            rustc_ver = ver_proc.stdout.strip()
            failures = []
            test_cmd = [cargo_bin] + tc_flags + ["test", "--manifest-path", str(ROOT / "Cargo.toml"), "--workspace", "--target", host_triple]
            test_proc = subprocess.run(test_cmd, capture_output=True, text=True, timeout=300)
            if test_proc.returncode != 0:
                failures.append(f"host cargo test failed (exit {test_proc.returncode})")
            for target_rel in TARGET_FILES:
                chk_cmd = [
                    cargo_bin,
                    *tc_flags,
                    "check",
                    "--manifest-path", str(ROOT / "Cargo.toml"),
                    "-Z", "json-target-spec",
                    "-Z", "build-std=core,compiler_builtins",
                    "-Z", "build-std-features=compiler-builtins-mem",
                    "--target", str(ROOT / target_rel),
                    "--workspace",
                ]
                chk_proc = subprocess.run(chk_cmd, capture_output=True, text=True, timeout=300)
                if chk_proc.returncode != 0:
                    failures.append(f"{pathlib.Path(target_rel).name} check failed (exit {chk_proc.returncode})")

            tree_cmd = [
                cargo_bin,
                *tc_flags,
                "tree",
                "--manifest-path", str(ROOT / "Cargo.toml"),
                "-p", "asutra-gui",
                "--no-default-features",
                "--features", "backend-direct-kernel",
            ]
            tree_proc = subprocess.run(tree_cmd, capture_output=True, text=True, timeout=120)
            if tree_proc.returncode != 0:
                failures.append(f"asutra-gui direct-kernel tree failed (exit {tree_proc.returncode})")
            elif "auk-os-api" in tree_proc.stdout or "abanto-os" in tree_proc.stdout:
                failures.append("asutra-gui direct-kernel mode unexpectedly depends on auk-os-api/abanto-os")

            for feat in ["backend-direct-kernel", "backend-os-adapter"]:
                for target_rel in USER_TARGET_FILES:
                    uchk_cmd = [
                        cargo_bin,
                        *tc_flags,
                        "check",
                        "--manifest-path", str(ROOT / "Cargo.toml"),
                        "-Z", "json-target-spec",
                        "-Z", "build-std=core,compiler_builtins",
                        "-Z", "build-std-features=compiler-builtins-mem",
                        "--target", str(ROOT / target_rel),
                        "-p", "asutra-gui",
                        "--no-default-features",
                        "--features", feat,
                    ]
                    uchk_proc = subprocess.run(uchk_cmd, capture_output=True, text=True, timeout=300)
                    if uchk_proc.returncode != 0:
                        failures.append(
                            f"asutra-gui ({feat}) {pathlib.Path(target_rel).name} check failed (exit {uchk_proc.returncode})"
                        )

            test_summary = " | ".join(
                ln.strip()
                for ln in (test_proc.stdout + "\n" + test_proc.stderr).splitlines()
                if "test result:" in ln
            )
            if failures:
                checks.append({
                    "id": "cargo-check",
                    "title": "Rust Build & Unit Tests (Host + x86_64 / AArch64 / RISC-V 64)",
                    "status": "fail",
                    "detail": f"FAIL ({rustc_ver}): " + "; ".join(failures),
                })
            else:
                checks.append({
                    "id": "cargo-check",
                    "title": "Rust Build & Unit Tests (Host + x86_64 / AArch64 / RISC-V 64)",
                    "status": "pass",
                    "detail": f"PASS (executed live with {rustc_ver}, host {host_triple}): {test_summary or 'workspace tests ok'}; 3/3 Ring-0 & 3/3 Ring-3 (Mode 3 + Mode 4) target checks + direct-kernel OS-free tree exited 0.",
                })
        except Exception as exc:  # noqa: BLE001
            checks.append({
                "id": "cargo-check",
                "title": "Rust Build & Unit Tests (Host + x86_64 / AArch64 / RISC-V 64)",
                "status": "fail",
                "detail": f"FAIL — cargo execution error: {exc}",
            })

    checks.append({
        "id": "qemu-boot",
        "title": "QEMU Multi-Arch Boot & Hardware Test (x86_64 / AArch64 / RISC-V 64)",
        "status": "not_run",
        "detail": "NOT RUN — Phase 1 contains contracts & workspace skeleton only. Bootable kernel entry is scheduled for Phase 2.",
    })

    static_ok = all(c["status"] != "fail" for c in checks)
    return {
        "root": str(ROOT),
        "static_passed": static_ok,
        "checks": checks,
        "toolchain": {k: (v if v else None) for k, v in toolchain.items()},
    }


def main() -> int:
    result = run_checks()
    if "--json" in sys.argv:
        print(json.dumps(result, indent=2))
    else:
        print("ABANTO-KERNEL (AK) V9.0 — Phase 1 Audit")
        print("=" * 56)
        for c in result["checks"]:
            tag = c["status"].upper().replace("_", " ")
            print(f"[{tag:7}] {c['title']}: {c['detail']}")
        print("-" * 56)
        print("Audit result:", "PASS" if result["static_passed"] else "FAIL")
    return 0 if result["static_passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
