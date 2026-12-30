# Contract Compatibility Matrix (SDK v1.0.0)

| Contract Crate | Expected Version | Consumed By | Layout Checks Locked | Live Runtime Status |
| --- | --- | --- | --- | --- |
| `auk-ipc-protocol` | `v1.0` | `auk-core-sdk` | `AukIpcHeader` (64 B), `AukSharedWindow` (32 B), `AukIpcEnvelope` (352 B) | Pending Phase 2 IPC |
| `auk-kernel-abi` | `v1.0` | `auk-core-sdk` | `AukBootDescriptor` (64 B), `AukMemoryRegion` (24 B), `AukSyscallFrame` (72 B) | Pending Phase 2 Kernel |
| `auk-os-api` | `v1.0` | `auk-app-sdk` | `AukVfsNodeMeta` (48 B), `AukPkgHeader` (40 B), `AukServiceRegistration` (24 B) | Pending Phase 4 OS |
| `auk-gui-api` | `v1.0` | `auk-gui-sdk` | `AukSurfaceDesc` (56 B), `AukInputEvent` (32 B), `AukSpatialTransform` (16 B) | Pending Phase 6 GUI |
| `auk-driver-api` | `v1.0` | `auk-driver-sdk` | `AukDriverManifest` (32 B), `AukDmaBufferDesc` (32 B), `AukDriverFaultReport` (24 B) | Pending Phase 3 & 8 Drivers |

All size/alignment assertions live in `tests/compat-suite/src/lib.rs` and run automatically when compiled with `rustc`.
