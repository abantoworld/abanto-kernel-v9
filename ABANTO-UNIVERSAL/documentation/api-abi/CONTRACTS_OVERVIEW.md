# ABANTO-KERNEL (AK) v9.0 — API & ABI Contract Summary (v1.1.0)

> **Naming Policy:** Canonical system artifacts are **`abanto-kernel.akb`** (Ring-0, `#![no_std]`, Zero Heap), **`abanto-os.aos`** (Ring-3, headless-capable), and **`asutra-gui.aui`** (Ring-3, GPU-native, OS-integrated & Direct Kernel modes). All legacy `abanto-*`, `Abanto*`, and `ABANTO_*` identifiers and v1.0 wire sizes are preserved 100%.

Every wire structure uses `#[repr(C)]` with explicit field alignment and compile-time `size_of`/`align_of` assertions:

| Crate | Contract Version | Dependencies | Core Types |
| --- | --- | --- | --- |
| `abanto-ipc-protocol` | `1.1.0` | None (`core` only) | `AbantoIpcHeader` (64 B), `AbantoSharedWindow` (32 B, granule-checked), `AbantoVersionOffer` (8 B), `AbantoIpcEnvelope` (352 B) |
| `abanto-kernel-abi` | `1.1.0` | `abanto-ipc-protocol` | `AbantoBootDescriptor` (64 B), `AbantoArtifactHeader` (64 B), `AbantoMemoryRegion` (24 B), `AbantoSyscallFrame` (72 B), `AbantoBootMode` (`DirectGuiMode = 5`), `AbantoCapRights` (8 B) |
| `abanto-driver-api` | `1.1.0` | `abanto-kernel-abi`, `abanto-ipc-protocol` | `AbantoDriverManifest` (32 B), `AbantoPlatformBusMatch` (32 B), `AbantoDmaBufferDesc` (32 B), `AbantoDriverFaultReport` (24 B), `AbantoDriverFaultReportV2` (32 B, 64-bit `fault_ip`) |
| `abanto-os-api` | `1.0.0` | `abanto-kernel-abi`, `abanto-ipc-protocol` | `AbantoServiceRegistration` (24 B), `AbantoVfsNodeMeta` (48 B), `AbantoPkgHeader` (40 B), `AbantoServiceRole` |
| `abanto-gui-api` | `1.0.0` | `abanto-ipc-protocol` | `AbantoSurfaceDesc` (56 B), `AbantoInputEvent` (32 B), `AbantoSpatialTransform` (16 B), `AbantoWindowMode` |
