#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0 OR MIT
# ABANTO Developer SDK v1.0 — Static Independence & Contract Compliance Auditor

from __future__ import annotations

import json
import pathlib
import re
import shutil
import sys
from typing import List

SDK_ROOT = pathlib.Path(__file__).resolve().parents[1]
KERNEL_REPO = SDK_ROOT.parent / "ABANTO-UNIVERSAL"

REQUIRED_DIRS = [
    "sdk/abanto-core-sdk/src",
    "sdk/abanto-app-sdk/src",
    "sdk/abanto-gui-sdk/src",
    "sdk/abanto-driver-sdk/src",
    "cli/abanto-dev/src",
    "examples/hello-world/src",
    "examples/hello-gui/src",
    "examples/sample-driver/src",
    "templates/template-app/src",
    "templates/template-gui-app/src",
    "templates/template-driver/src",
    "tests/compat-suite/src",
    "tools",
    "docs",
]

NO_STD_FILES = [
    "sdk/abanto-core-sdk/src/lib.rs",
    "sdk/abanto-app-sdk/src/lib.rs",
    "sdk/abanto-gui-sdk/src/lib.rs",
    "sdk/abanto-driver-sdk/src/lib.rs",
    "examples/hello-world/src/lib.rs",
    "examples/hello-gui/src/lib.rs",
    "examples/sample-driver/src/lib.rs",
    "templates/template-app/src/lib.rs",
    "templates/template-gui-app/src/lib.rs",
    "templates/template-driver/src/lib.rs",
    "tests/compat-suite/src/lib.rs",
]

ALL_CARGO_TOMLS = [
    "Cargo.toml",
    "sdk/abanto-core-sdk/Cargo.toml",
    "sdk/abanto-app-sdk/Cargo.toml",
    "sdk/abanto-gui-sdk/Cargo.toml",
    "sdk/abanto-driver-sdk/Cargo.toml",
    "cli/abanto-dev/Cargo.toml",
    "examples/hello-world/Cargo.toml",
    "examples/hello-gui/Cargo.toml",
    "examples/sample-driver/Cargo.toml",
    "templates/template-app/Cargo.toml",
    "templates/template-gui-app/Cargo.toml",
    "templates/template-driver/Cargo.toml",
    "tests/compat-suite/Cargo.toml",
]

FORBIDDEN_INTERNAL_CRATES = [
    "abanto-kernel",
    "abanto-os",
    "asutra-gui",
    "abanto-cli",
]

FORBIDDEN_INTERNAL_PATHS = [
    "ABANTO-UNIVERSAL/kernel/",
    "ABANTO-UNIVERSAL/os/",
    "ABANTO-UNIVERSAL/gui/",
    "ABANTO-UNIVERSAL/cli/",
    "ABANTO-UNIVERSAL/drivers/",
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


def balanced_delimiters(text: str) -> bool:
    stack: List[str] = []
    pairs = {")": "(", "]": "[", "}": "{"}
    for ch in text:
        if ch in "([{":
            stack.append(ch)
        elif ch in ")]}":
            if not stack or stack[-1] != pairs[ch]:
                return False
            stack.pop()
    return not stack


def run_checks() -> dict:
    checks = []

    missing_dirs = [d for d in REQUIRED_DIRS if not (SDK_ROOT / d).is_dir()]
    checks.append({
        "id": "sdk-dirs",
        "title": "SDK Repository Structure",
        "status": "pass" if not missing_dirs else "fail",
        "detail": (
            f"{len(REQUIRED_DIRS)}/{len(REQUIRED_DIRS)} required directories present"
            if not missing_dirs
            else f"Missing directories: {', '.join(missing_dirs)}"
        ),
    })

    no_std_bad = []
    std_leaks = []
    delim_bad = []
    for rel in NO_STD_FILES:
        p = SDK_ROOT / rel
        if not p.is_file():
            no_std_bad.append(f"{rel} (missing)")
            continue
        raw = p.read_text(encoding="utf-8")
        if "#![no_std]" not in raw:
            no_std_bad.append(rel)
        stripped = strip_comments_and_strings(raw)
        if re.search(r"\bstd::", stripped):
            std_leaks.append(rel)
        if not balanced_delimiters(stripped):
            delim_bad.append(rel)

    cli_main = SDK_ROOT / "cli/abanto-dev/src/main.rs"
    if cli_main.is_file():
        stripped_cli = strip_comments_and_strings(cli_main.read_text(encoding="utf-8"))
        if not balanced_delimiters(stripped_cli):
            delim_bad.append("cli/abanto-dev/src/main.rs")

    checks.append({
        "id": "sdk-no-std",
        "title": "#![no_std] Enforcement (SDKs, Examples, Templates, Compat Suite)",
        "status": "pass" if (not no_std_bad and not std_leaks) else "fail",
        "detail": (
            f"{len(NO_STD_FILES)}/{len(NO_STD_FILES)} crates declare #![no_std]; 0 std:: references (std allowed only in host CLI abanto-dev)"
            if (not no_std_bad and not std_leaks)
            else f"no_std missing: {no_std_bad}; std:: leaks: {std_leaks}"
        ),
    })

    checks.append({
        "id": "sdk-delimiters",
        "title": "Static Rust Delimiter Balance",
        "status": "pass" if not delim_bad else "fail",
        "detail": (
            f"{len(NO_STD_FILES) + 1}/{len(NO_STD_FILES) + 1} Rust source files pass delimiter balance check"
            if not delim_bad
            else f"Unbalanced delimiters in: {', '.join(delim_bad)}"
        ),
    })

    internal_violations = []
    contract_paths_missing = []
    for rel in ALL_CARGO_TOMLS:
        p = SDK_ROOT / rel
        if not p.is_file():
            internal_violations.append(f"{rel} (missing)")
            continue
        lines = [line.split("#", 1)[0] for line in p.read_text(encoding="utf-8").splitlines()]
        cleaned = "\n".join(lines)
        for bad_crate in FORBIDDEN_INTERNAL_CRATES:
            if re.search(rf"^\s*{re.escape(bad_crate)}\s*=", cleaned, flags=re.M):
                internal_violations.append(f"{rel} -> {bad_crate}")
        for bad_path in FORBIDDEN_INTERNAL_PATHS:
            if bad_path in cleaned:
                internal_violations.append(f"{rel} -> {bad_path}")
        for m in re.finditer(r'path\s*=\s*"([^"]*ABANTO-UNIVERSAL/contracts/[^"]+)"', cleaned):
            target = (p.parent / m.group(1)).resolve()
            if not (target / "Cargo.toml").is_file():
                contract_paths_missing.append(f"{rel} -> {m.group(1)}")

    checks.append({
        "id": "sdk-zero-internals",
        "title": "Zero Private Kernel/OS/GUI/CLI Dependencies",
        "status": "pass" if (not internal_violations and not contract_paths_missing) else "fail",
        "detail": (
            f"{len(ALL_CARGO_TOMLS)}/{len(ALL_CARGO_TOMLS)} Cargo manifests consume ONLY versioned contracts; all contract path links resolve"
            if (not internal_violations and not contract_paths_missing)
            else f"Violations: {internal_violations}; missing contracts: {contract_paths_missing}"
        ),
    })

    gui_app_leak = []
    for rel in ["sdk/abanto-app-sdk/Cargo.toml", "examples/hello-world/Cargo.toml", "templates/template-app/Cargo.toml"]:
        txt = (SDK_ROOT / rel).read_text(encoding="utf-8")
        if "abanto-gui-api" in txt or "abanto-gui-sdk" in txt:
            gui_app_leak.append(rel)
    checks.append({
        "id": "sdk-headless-app",
        "title": "Headless Application Independence (No GUI Dependency)",
        "status": "pass" if not gui_app_leak else "fail",
        "detail": (
            "abanto-app-sdk, hello-world, and template-app have zero GUI dependency"
            if not gui_app_leak
            else f"Unexpected GUI deps in: {', '.join(gui_app_leak)}"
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
            "id": "sdk-cargo-test",
            "title": "Rust Build, Unit & Compat Tests (Host + 3 Bare-Metal Arches)",
            "status": "not_run",
            "detail": (
                "NOT RUN — static audit mode only. Pass --run-cargo to execute real cargo test and 3-arch bare-metal checks."
                if rust_ready
                else "NOT RUN — rustc/cargo not found in PATH. Install the pinned toolchain and pass --run-cargo."
            ),
        })
    elif not rust_ready:
        checks.append({
            "id": "sdk-cargo-test",
            "title": "Rust Build, Unit & Compat Tests (Host + 3 Bare-Metal Arches)",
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
            test_cmd = [cargo_bin] + tc_flags + ["test", "--manifest-path", str(SDK_ROOT / "Cargo.toml"), "--workspace", "--target", host_triple]
            test_proc = subprocess.run(test_cmd, capture_output=True, text=True, timeout=300)
            if test_proc.returncode != 0:
                failures.append(f"host cargo test failed (exit {test_proc.returncode})")
            target_dir = KERNEL_REPO / "tools" / "build" / "targets"
            for tname in ["x86_64-abanto-none.json", "aarch64-abanto-none.json", "riscv64-abanto-none.json"]:
                chk_cmd = [
                    cargo_bin,
                    *tc_flags,
                    "check",
                    "--manifest-path", str(SDK_ROOT / "Cargo.toml"),
                    "-Z", "json-target-spec",
                    "-Z", "build-std=core,compiler_builtins",
                    "-Z", "build-std-features=compiler-builtins-mem",
                    "--target", str(target_dir / tname),
                    "-p", "abanto-core-sdk", "-p", "abanto-app-sdk", "-p", "abanto-gui-sdk", "-p", "abanto-driver-sdk",
                    "-p", "example-hello-world", "-p", "example-hello-gui", "-p", "example-sample-driver",
                    "-p", "abanto-sdk-compat-suite",
                ]
                chk_proc = subprocess.run(chk_cmd, capture_output=True, text=True, timeout=300)
                if chk_proc.returncode != 0:
                    failures.append(f"{tname} check failed (exit {chk_proc.returncode})")
            test_summary = " | ".join(
                ln.strip()
                for ln in (test_proc.stdout + "\n" + test_proc.stderr).splitlines()
                if "test result:" in ln
            )
            if failures:
                checks.append({
                    "id": "sdk-cargo-test",
                    "title": "Rust Build, Unit & Compat Tests (Host + 3 Bare-Metal Arches)",
                    "status": "fail",
                    "detail": f"FAIL ({rustc_ver}): " + "; ".join(failures),
                })
            else:
                checks.append({
                    "id": "sdk-cargo-test",
                    "title": "Rust Build, Unit & Compat Tests (Host + 3 Bare-Metal Arches)",
                    "status": "pass",
                    "detail": f"PASS (executed live with {rustc_ver}, host {host_triple}): {test_summary or 'workspace tests ok'}; 3/3 bare-metal target checks exited 0.",
                })
        except Exception as exc:  # noqa: BLE001
            checks.append({
                "id": "sdk-cargo-test",
                "title": "Rust Build, Unit & Compat Tests (Host + 3 Bare-Metal Arches)",
                "status": "fail",
                "detail": f"FAIL — cargo execution error: {exc}",
            })

    checks.append({
        "id": "sdk-live-runtime",
        "title": "Live Kernel Execution (Hello World, ASUTRA GUI, Sample Driver)",
        "status": "not_run",
        "detail": "NOT RUN — ABANTO-KERNEL (Phase 2), HAL (Phase 3), ABANTO-OS (Phase 4), and ASUTRA-GUI (Phase 6) runtimes are NOT IMPLEMENTED yet.",
    })

    static_passed = all(c["status"] != "fail" for c in checks)
    return {
        "root": str(SDK_ROOT),
        "kernel_repo_present": KERNEL_REPO.is_dir(),
        "static_passed": static_passed,
        "checks": checks,
        "toolchain": {k: (v if v else None) for k, v in toolchain.items()},
    }


def main() -> int:
    result = run_checks()
    if "--json" in sys.argv:
        print(json.dumps(result, indent=2))
    else:
        print("ABANTO-KERNEL (AK) Developer SDK v1.0 — Audit")
        print("=" * 56)
        for c in result["checks"]:
            tag = c["status"].upper().replace("_", " ")
            print(f"[{tag:7}] {c['title']}: {c['detail']}")
        print("-" * 56)
        print("Audit result:", "PASS" if result["static_passed"] else "FAIL")
    return 0 if result["static_passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
