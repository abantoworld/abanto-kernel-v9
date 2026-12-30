# Contract Compatibility Matrix (SDK v1.0.0)

| Contract Crate | Expected Version | Consumed By | Layout Checks Locked | Live Runtime Status |
| --- | --- | --- | --- | --- |
| `abanto-ipc-protocol` | `v1.0` | `abanto-core-sdk` | `AbantoIpcHeader` (64 B), `AbantoSharedWindow` (32 B), `AbantoIpcEnvelope` (352 B) | Pending Phase 2 IPC |
| `abanto-kernel-abi` | `v1.0` | `abanto-core-sdk` | `AbantoBootDescriptor` (64 B), `AbantoMemoryRegion` (24 B), `AbantoSyscallFrame` (72 B) | Pending Phase 2 Kernel |
| `abanto-os-api` | `v1.0` | `abanto-app-sdk` | `AbantoVfsNodeMeta` (48 B), `AbantoPkgHeader` (40 B), `AbantoServiceRegistration` (24 B) | Pending Phase 4 OS |
| `abanto-gui-api` | `v1.0` | `abanto-gui-sdk` | `AbantoSurfaceDesc` (56 B), `AbantoInputEvent` (32 B), `AbantoSpatialTransform` (16 B) | Pending Phase 6 GUI |
| `abanto-driver-api` | `v1.0` | `abanto-driver-sdk` | `AbantoDriverManifest` (32 B), `AbantoDmaBufferDesc` (32 B), `AbantoDriverFaultReport` (24 B) | Pending Phase 3 & 8 Drivers |

All size/alignment assertions live in `tests/compat-suite/src/lib.rs` and run automatically when compiled with `rustc`.
