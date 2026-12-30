# ABANTO-KERNEL (AK) v9.0 — API & ABI Contract Summary (v1.1.0)

> **Naming Policy:** Canonical system artifacts are **`abanto-kernel.akb`** (Ring-0, `#![no_std]`, Zero Heap), **`abanto-os.aos`** (Ring-3, headless-capable), and **`asutra-gui.aui`** (Ring-3, GPU-native, OS-integrated & Direct Kernel modes). All legacy `auk-*`, `Auk*`, and `AUK_*` identifiers and v1.0 wire sizes are preserved 100%.

Every wire structure uses `#[repr(C)]` with explicit field alignment and compile-time `size_of`/`align_of` assertions:

| Crate | Contract Version | Dependencies | Core Types |
| --- | --- | --- | --- |
| `auk-ipc-protocol` | `1.1.0` | None (`core` only) | `AukIpcHeader` (64 B), `AukSharedWindow` (32 B, granule-checked), `AukVersionOffer` (8 B), `AukIpcEnvelope` (352 B) |
| `auk-kernel-abi` | `1.1.0` | `auk-ipc-protocol` | `AukBootDescriptor` (64 B), `AukArtifactHeader` (64 B), `AukMemoryRegion` (24 B), `AukSyscallFrame` (72 B), `AukBootMode` (`DirectGuiMode = 5`), `AukCapRights` (8 B) |
| `auk-driver-api` | `1.1.0` | `auk-kernel-abi`, `auk-ipc-protocol` | `AukDriverManifest` (32 B), `AukPlatformBusMatch` (32 B), `AukDmaBufferDesc` (32 B), `AukDriverFaultReport` (24 B), `AukDriverFaultReportV2` (32 B, 64-bit `fault_ip`) |
| `auk-os-api` | `1.0.0` | `auk-kernel-abi`, `auk-ipc-protocol` | `AukServiceRegistration` (24 B), `AukVfsNodeMeta` (48 B), `AukPkgHeader` (40 B), `AukServiceRole` |
| `auk-gui-api` | `1.0.0` | `auk-ipc-protocol` | `AukSurfaceDesc` (56 B), `AukInputEvent` (32 B), `AukSpatialTransform` (16 B), `AukWindowMode` |
