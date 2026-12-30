# ABANTO-KERNEL (AK) Developer SDK v1.0 (`ABANTO-DEV-SDK`)

Independent Rust developer toolkit inside the **ABANTO-KERNEL (AK) V9.0 monorepo** for building headless applications, `ASUTRA-GUI` apps, and isolated drivers against **versioned contracts only**.

> **Naming Note:** Canonical project branding is **ABANTO-KERNEL (AK)**. Existing Rust crate and ABI identifiers (`abanto-*`, `Abanto*`, `ABANTO_*`) are intentionally preserved during Wave 0 for API/ABI stability.

## Strict Independence Guarantees

- Separate Cargo workspace inside the AK monorepo.
- **Zero dependency** on `abanto-kernel`, `abanto-os`, `asutra-gui`, or `abanto-cli` internals.
- Every SDK crate, example, template, and compatibility test declares `#![no_std]` with zero `std::` references.
- Host developer CLI (`cli/abanto-dev`) uses `std` strictly for workstation tasks and is never linked into OS/kernel binaries.
- Zero operating-system kernel code copied from Windows, Linux, macOS, BSD, or POSIX.

## Workspace Contents

- `sdk/abanto-core-sdk` — `#![no_std]` IPC envelope builder, version negotiation, capability attenuation, syscall frame builder, `AbantoTransport` trait
- `sdk/abanto-app-sdk` — `#![no_std]` headless application lifecycle, `APKG` package header builder, service registration messages
- `sdk/abanto-gui-sdk` — `#![no_std]` `ASUTRA-GUI` surface descriptor builder, fixed-point 16.16 transforms, BGRA software rectangle renderer, commit IPC messages
- `sdk/abanto-driver-sdk` — `#![no_std]` driver manifest builder, DMA window validator, fault report helper, `AbantoDriver` lifecycle trait
- `cli/abanto-dev` — host CLI (`version`, `abi-info`, `doctor`, `new`, `check-manifest`)
- `examples/` — `hello-world`, `hello-gui`, `sample-driver` (all `#![no_std]`)
- `templates/` — `template-app`, `template-gui-app`, `template-driver`
- `tests/compat-suite` — compile-time ABI layout & contract version lock suite
- `tools/` — `verify-sdk.py` (static & `--run-cargo` evidence-based audit) and `test-on-pc.sh`

## Honest Verification Status

| Check | Status |
| --- | --- |
| Static structure, `#![no_std]`, zero internals, contract link resolution | Run `python3 tools/verify-sdk.py` |
| Live `cargo test --workspace` & 3-arch bare-metal checks | Run `python3 tools/verify-sdk.py --run-cargo` *(requires pinned `nightly-2026-12-30`)* |
| Live bare-metal execution on `ABANTO-KERNEL` / `ABANTO-OS` / `ASUTRA-GUI` | **NOT IMPLEMENTED** *(runtime phases 2, 3, 4, and 6 pending)* |

## Quickstart on Your PC

Extract `ABANTO-UNIVERSAL/` and `ABANTO-DEV-SDK/` into the same parent folder, then run:

```bash
cd ABANTO-DEV-SDK
chmod +x tools/test-on-pc.sh
./tools/test-on-pc.sh
```
