# Real PC Setup & Verification Guide

ABANTO Universal Kernel v9.0 is built to execute on real PC hardware and QEMU virtual machines — **not** inside a browser runtime.

## Prerequisites (Linux / WSL2 / macOS)

1. Install Rust via `rustup` and enable nightly bare-metal components:
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   rustup toolchain install nightly --component rust-src llvm-tools-preview clippy rustfmt
   ```
2. Install QEMU (needed starting in Phase 2 for `x86_64` boot tests):
   - Ubuntu / Debian / WSL2: `sudo apt install qemu-system-x86`
   - Arch Linux: `sudo pacman -S qemu-system-x86`
   - macOS: `brew install qemu`

## Phase 1 Verification Commands

```bash
tar -xzf abanto-universal-v9-phase1.tar.gz
cd ABANTO-UNIVERSAL
python3 tools/build/verify-phase1.py
chmod +x tools/build/check-on-pc.sh
./tools/build/check-on-pc.sh
```

Note: The workspace uses `#![no_std]` and `panic = "abort"` across bare-metal targets. Contract unit tests run cleanly against your host triple via `cargo test --target <host>`.
