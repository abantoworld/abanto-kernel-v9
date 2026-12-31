#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0 OR MIT
# ABANTO-KERNEL (AK) v9.0 — All-Device 3-Arch QEMU Test Harness Wrapper

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec python3 -u "${SCRIPT_DIR}/test-all-devices.py" "$@"
