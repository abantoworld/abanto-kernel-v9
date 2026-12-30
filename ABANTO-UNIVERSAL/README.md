# ABANTO-KERNEL (AK) V9.0

**Status:** Phase 1 Foundation + Wave 0 Baseline/CI/Tooling Hardening *(Runtime kernels NOT IMPLEMENTED — Phase 2 not started)*  
**Architecture:** **ONE Single Unified Universal Kernel** — single monorepo source codebase, shared kernel core, zero architecture-specific forks.  
**Mandatory CPU Architectures:** `x86_64`, `AArch64`, `RISC-V 64`  
**Mandatory Device Categories:** Desktop & Laptop, Server & Workstation, Mobile & Tablet, Embedded Systems, IoT Devices, and Future Hardware Platforms.  
**Runtime Target:** Bare-metal and virtualized hardware — this repository is **not** a web application.

> **Naming Note:** Canonical project branding is **ABANTO-KERNEL (AK)**. Existing Rust ABI/crate identifiers (`Abanto*`, `ABANTO_*`, `abanto-*`) are intentionally preserved during Wave 0 for API/ABI stability until an explicitly authorized contract wave.

## Honest Implementation Status

| Phase | Scope | Status |
| --- | --- | --- |
| Phase 1 | Repository structure, Rust workspace, 3 target JSON specs, 5 `#![no_std]` contracts, static auditor | **AUTHORED / PARTIAL** *(Contracts & skeletons only; Wave 1–3 ABI remediations pending)* |
| Wave 0 | Monorepo Git baseline, pinned `nightly-2026-12-30` toolchain, hardened CI, evidence-based auditors, alias parity, AK docs | **COMPLETE (Pending independent Wave 0 audit)** |
| Phase 2 | Bootable kernel core (`x86_64` + multi-arch HAL entry contracts) | **NOT IMPLEMENTED** *(NOT AUTHORIZED)* |
| Phase 3 | Universal HAL (`CPU`, `Memory`, `Interrupt`, `Timer`, `DMA`, `PCI/DT/ACPI`, `Platform`, `Device`) | **NOT IMPLEMENTED** |
| Phase 4 | Independent `ABANTO-OS` (services, ABANTO-VFS / AFS, networking, package manager) | **NOT IMPLEMENTED** |
| Phase 5 | Independent `ABANTO-CLI` (shell, commands, scripting, recovery console) | **NOT IMPLEMENTED** |
| Phase 6 | Independent `ASUTRA-GUI` (display, renderer, compositor, window manager) | **NOT IMPLEMENTED** |
| Phase 7 | Full `AArch64` and `RISC-V 64` runtime parity | **NOT IMPLEMENTED** |
| Phase 8 | Universal Driver expansion (GPU, USB, Wi-Fi, Bluetooth, Audio, Storage, SoC peripherals) | **NOT IMPLEMENTED** |
| Phase 9 | Distributed mesh, formal verification, time-travel debugger, 3D/XR | **NOT IMPLEMENTED** |

## Verify & Compile (Host + 3 Bare-Metal Architectures)

Install the pinned Rust nightly toolchain with `rust-src` and `llvm-tools-preview`:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup toolchain install nightly-2026-12-30 --component rust-src llvm-tools-preview clippy rustfmt
```

Run evidence-based verification (passes `--run-cargo` to execute real `cargo test` and 3-arch bare-metal checks):

```bash
python3 tools/build/verify-phase1.py --run-cargo
chmod +x tools/build/check-on-pc.sh
./tools/build/check-on-pc.sh
```

See `documentation/development-guides/REAL_PC_SETUP.md` for `x86_64`, `AArch64`, and `RISC-V 64` setup details.
