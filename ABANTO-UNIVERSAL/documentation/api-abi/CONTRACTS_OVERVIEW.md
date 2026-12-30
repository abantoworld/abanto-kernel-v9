# ABANTO-UNIVERSAL API & ABI Contract Summary (v1.0.0)

Every wire structure uses `#[repr(C)]` with explicit field alignment and compile-time size assertions:

| Crate | Contract Version | Dependencies | Core Types & Sizes |
| --- | --- | --- | --- |
| `auk-ipc-protocol` | `1.0.0` | None (`core` only) | `AukIpcHeader` (64 B), `AukSharedWindow` (32 B), `AukVersionOffer` (8 B), `AukIpcEnvelope` |
| `auk-kernel-abi` | `1.0.0` | `auk-ipc-protocol` | `AukBootDescriptor` (64 B), `AukMemoryRegion` (24 B), `AukSyscallFrame` (72 B), `AukCapRights` (8 B) |
| `auk-driver-api` | `1.0.0` | `auk-kernel-abi`, `auk-ipc-protocol` | `AukDriverManifest`, `AukDmaBufferDesc`, `AukDriverFaultReport`, `AukDriverCategory` |
| `auk-os-api` | `1.0.0` | `auk-kernel-abi`, `auk-ipc-protocol` | `AukServiceRegistration`, `AukVfsNodeMeta`, `AukPkgHeader`, `AukServiceRole` |
| `auk-gui-api` | `1.0.0` | `auk-ipc-protocol` | `AukSurfaceDesc`, `AukInputEvent`, `AukSpatialTransform`, `AukWindowMode` |

Notice: `AukIpcHeader` and `AukBootDescriptor` are 64 bytes (cache-line aligned on x86_64/AArch64/RISC-V 64).
