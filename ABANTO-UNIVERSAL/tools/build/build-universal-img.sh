#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0 OR MIT
# ABANTO-KERNEL (AK) v9.0 — Single-Command Universal Image Builder
# Builds strictly ONE universal file per layer:
#   - `dist/abanto-kernel.akb` (Pure Ring-0 `FATK` container — x86_64/AArch64/RISC-V 64 kernels only)
#   - `dist/abanto-os.aos` (`AUIR 0xFFFF` universal OS)
#   - `dist/asutra-gui.aui` (`AUIR 0xFFFF` universal GUI, Mode 4 direct bootable)
#   - `dist/abanto-drivers.adm` (`AUIR 0xFFFF` unified 8-class driver bundle)
#   - `dist/hello-world.aep` (`AUIR 0xFFFF` universal app)
#   - `BOOTX64.EFI` / `BOOTAA64.EFI` UEFI loaders
#   - `dist/abanto-universal.img` (GPT + FAT32 ESP >=65,525 clusters + Partition 2 pure `FATK`)

set -euo pipefail

UNIVERSAL_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
MONO_ROOT="$(cd "${UNIVERSAL_ROOT}/.." && pwd)"
cd "${UNIVERSAL_ROOT}"

echo "==> [1/3] Checking custom bare-metal target JSON specs..."
for spec in \
  "tools/build/targets/x86_64-abanto-none.json" \
  "tools/build/targets/aarch64-abanto-none.json" \
  "tools/build/targets/riscv64-abanto-none.json"; do
  test -f "${spec}" || { echo "ERROR: missing ${spec}" >&2; exit 1; }
  echo "    [OK] ${spec}"
done

echo "==> [2/3] Building single universal file-per-layer artifacts & dist/abanto-universal.img..."
python3 -u tools/build/verify-phase1.py --run-cargo

echo "==> [3/3] Verifying GPT, MBR, FAT32 (>=65,525 clusters), pure FATK & AUIR (0xFFFF) layout..."
python3 tools/image-builder/build_universal_image.py --verify-only

echo ""
echo "=== Single Universal File Set Ready ==="
ls -lh \
  "${MONO_ROOT}/dist/abanto-universal.img" \
  "${MONO_ROOT}/dist/abanto-kernel.akb" \
  "${MONO_ROOT}/dist/abanto-os.aos" \
  "${MONO_ROOT}/dist/asutra-gui.aui" \
  "${MONO_ROOT}/dist/abanto-drivers.adm" \
  "${MONO_ROOT}/dist/hello-world.aep"
ls -lh "${UNIVERSAL_ROOT}/target/abanto-boot/efi/"*.EFI 2>/dev/null || true
echo ""
echo "Run all-device 3-arch QEMU verification:"
echo "  bash ABANTO-UNIVERSAL/tools/build/test-all-devices.sh"
