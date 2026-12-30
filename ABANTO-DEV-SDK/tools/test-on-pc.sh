#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0 OR MIT
# ABANTO Developer SDK v1.0 — Real PC Compilation, Test & Cross-Arch Check Script
# Ensure ABANTO-DEV-SDK/ and ABANTO-UNIVERSAL/ are extracted side by side.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SDK_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
KERNEL_TARGETS="${SDK_ROOT}/../ABANTO-UNIVERSAL/tools/build/targets"
cd "${SDK_ROOT}"

echo "1) Running static SDK independence & contract audit..."
python3 tools/verify-sdk.py

echo "2) Verifying Rust toolchain..."
if ! command -v rustc >/dev/null 2>&1 || ! command -v cargo >/dev/null 2>&1; then
  echo "ERROR: rustc/cargo not found. Install via https://rustup.rs and run:"
  echo "  rustup toolchain install nightly --component rust-src llvm-tools-preview clippy rustfmt"
  exit 1
fi

HOST_TRIPLE="$(rustc -vV | awk '/^host:/ {print $2}')"
echo "Host triple: ${HOST_TRIPLE}"

echo "3) Running unit & compatibility tests on host triple..."
cargo test --workspace --target "${HOST_TRIPLE}"

echo "4) Running host CLI smoke checks..."
cargo run -p abanto-dev --target "${HOST_TRIPLE}" -- abi-info
cargo run -p abanto-dev --target "${HOST_TRIPLE}" -- doctor || true
cargo run -p abanto-dev --target "${HOST_TRIPLE}" -- check-manifest examples/hello-world/Cargo.toml
cargo run -p abanto-dev --target "${HOST_TRIPLE}" -- check-manifest examples/hello-gui/Cargo.toml
cargo run -p abanto-dev --target "${HOST_TRIPLE}" -- check-manifest examples/sample-driver/Cargo.toml

echo "5) Cross-checking #![no_std] SDK crates & examples for bare-metal x86_64..."
cargo +nightly check \
  -Z json-target-spec \
  -Z build-std=core,compiler_builtins \
  -Z build-std-features=compiler-builtins-mem \
  --target "${KERNEL_TARGETS}/x86_64-abanto-none.json" \
  -p abanto-core-sdk -p abanto-app-sdk -p abanto-gui-sdk -p abanto-driver-sdk \
  -p example-hello-world -p example-hello-gui -p example-sample-driver \
  -p abanto-sdk-compat-suite

echo "6) Cross-checking #![no_std] SDKs for AArch64 and RISC-V 64..."
for TARGET_FILE in aarch64-abanto-none.json riscv64-abanto-none.json; do
  cargo +nightly check \
    -Z json-target-spec \
    -Z build-std=core,compiler_builtins \
    -Z build-std-features=compiler-builtins-mem \
    --target "${KERNEL_TARGETS}/${TARGET_FILE}" \
    -p abanto-core-sdk -p abanto-app-sdk -p abanto-gui-sdk -p abanto-driver-sdk
done

echo "All ABANTO-DEV-SDK host tests and multi-arch bare-metal checks completed."
