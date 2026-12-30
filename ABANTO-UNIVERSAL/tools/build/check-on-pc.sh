#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

echo "==> Verifying 3 custom bare-metal target JSON specs..."
for spec in \
  "tools/build/targets/x86_64-abanto-none.json" \
  "tools/build/targets/aarch64-abanto-none.json" \
  "tools/build/targets/riscv64-abanto-none.json"; do
  if [ ! -f "$spec" ]; then
    echo "ERROR: Missing custom target spec: $spec" >&2
    exit 1
  fi
  echo "    [OK] $spec"
done

echo "==> Running ABANTO-KERNEL v9.0 static, Cargo & 3-Arch QEMU verification..."
if ! python3 -u tools/build/verify-phase1.py --run-cargo --run-qemu; then
  echo "ERROR: verify-phase1.py --run-cargo --run-qemu failed. Running direct Cargo diagnostics..." >&2
  echo "--- Direct diagnostic: cargo check-contracts-x86 ---" >&2
  cargo check-contracts-x86 >&2 || true
  echo "--- Direct diagnostic: cargo test --lib ---" >&2
  cargo test --workspace --lib >&2 || true
  exit 1
fi

echo "==> Running host unit tests for abanto-boot-manager (Hardware Bootstrap Layer)..."
cargo test -p abanto-boot-manager

echo "==> Running host unit tests for abanto-kernel..."
cargo test -p abanto-kernel

echo "==> Running host unit tests for abanto-drivers (Crypto, SHA3 Merkle, RS(512,480), NVMe IPC)..."
cargo test -p abanto-drivers

echo "==> Running host unit tests for abanto-os (apm hot-swap & auto-rollback)..."
cargo test -p abanto-os

echo "==> Checking ASUTRA-GUI Mode 4 (Direct Kernel, zero OS dependency)..."
cargo check -p asutra-gui --no-default-features --features backend-direct-kernel

echo "==> Checking 3-arch bare-metal boot-manager & kernel..."
cargo check-boot-x86
cargo check-boot-arm64
cargo check-boot-riscv64
cargo check-kernel-x86
cargo check-kernel-arm64
cargo check-kernel-riscv64

echo "==> Verifying Polyglot FATK+FATM abanto-kernel.akb & dist/abanto-universal.img..."
python3 tools/image-builder/build_universal_image.py --verify-only

echo "==> All 21/21 gates and 3-arch live QEMU boot checks complete."
