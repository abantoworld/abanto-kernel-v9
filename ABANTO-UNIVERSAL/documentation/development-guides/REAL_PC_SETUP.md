# Universal Multi-Architecture Workstation Setup & Verification Guide

**ABANTO-KERNEL (AK) V9.0** is engineered as **one single universal operating system kernel** for Desktop/Laptop, Server/Workstation, Mobile/Tablet, Embedded Systems, IoT Devices, and Future Hardware Platforms across **`x86_64`**, **`AArch64`**, and **`RISC-V 64`** — **not** a browser application and **not** PC-only.

## Prerequisites (Linux / WSL2 / macOS)

1. Install the pinned Rust nightly toolchain (matching `ABANTO-UNIVERSAL/rust-toolchain.toml`):
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   rustup toolchain install nightly-2026-12-30 --component rust-src llvm-tools-preview clippy rustfmt
   ```
2. Install QEMU emulators for upcoming Phase 2+ multi-arch boot verification:
   - Ubuntu / Debian / WSL2:
     `sudo apt install qemu-system-x86 qemu-system-arm qemu-system-misc`
   - Arch Linux:
     `sudo pacman -S qemu-system-x86 qemu-system-aarch64 qemu-system-riscv`
   - macOS:
     `brew install qemu`

> Note: No QEMU boot test or physical hardware test has passed yet because Phase 2+ runtime kernels are **NOT IMPLEMENTED**.

## Wave 0 / Phase 1 Verification Commands

Run from the monorepo root or `ABANTO-UNIVERSAL/`:

```bash
cd ABANTO-UNIVERSAL
python3 tools/build/verify-phase1.py               # static audit only
python3 tools/build/verify-phase1.py --run-cargo   # runs live cargo test + 3-arch checks
chmod +x tools/build/check-on-pc.sh
./tools/build/check-on-pc.sh
```

Bare-metal custom JSON target specs require unstable nightly flags:
`-Z json-target-spec -Z build-std=core,compiler_builtins -Z build-std-features=compiler-builtins-mem`.

Convenience Cargo aliases (defined in `ABANTO-UNIVERSAL/.cargo/config.toml`):
- `check-contracts-x86`, `check-contracts-arm64`, `check-contracts-riscv64`
- `check-kernel-x86`, `check-kernel-arm64`, `check-kernel-riscv64`
