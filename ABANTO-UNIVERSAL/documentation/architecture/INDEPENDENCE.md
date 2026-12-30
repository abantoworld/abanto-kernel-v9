# Strict Independence Architecture — ABANTO-KERNEL (AK) v9.0

ABANTO V9 enforces strict compile-time dependency boundaries across **one unified kernel (`abanto-kernel.akb`)** and **two independent Ring-3 systems (`abanto-os.aos`, `asutra-gui.aui`)** inside one monorepo:

| Component | Artifact / Role | Allowed Dependencies | Forbidden Dependencies |
| --- | --- | --- | --- |
| `abanto-ipc-protocol` | IPC Wire Contract (`core`) | None (`core` only) | Everything else |
| `abanto-kernel-abi` | Ring-0 ABI Contract | `abanto-ipc-protocol` | `abanto-os-api`, `abanto-gui-api`, OS, GUI, CLI |
| `abanto-driver-api` | Isolated Driver Contract | `abanto-kernel-abi`, `abanto-ipc-protocol` | `abanto-os-api`, `abanto-gui-api`, OS, GUI, `abanto-kernel` |
| `abanto-os-api` | Ring-3 OS Contract | `abanto-kernel-abi`, `abanto-ipc-protocol` | `abanto-gui-api`, `ASUTRA-GUI`, `abanto-kernel` |
| `abanto-gui-api` | Ring-3 GUI Contract | `abanto-ipc-protocol` | `abanto-kernel`, `abanto-os` internals |
| `abanto-kernel` | **`abanto-kernel.akb`** *(Ring-0, `#![no_std]`, Zero Heap)* | `abanto-kernel-abi`, `abanto-ipc-protocol`, `abanto-driver-api` | `abanto-os-api`, `abanto-gui-api`, OS, GUI, CLI, apps, `alloc`, `std` |
| `abanto-os` | **`abanto-os.aos`** *(Ring-3, runs WITHOUT GUI)* | `abanto-os-api`, `abanto-kernel-abi`, `abanto-ipc-protocol`, `abanto-driver-api` | `abanto-gui-api`, `ASUTRA-GUI`, `abanto-kernel` internals |
| `abanto-drivers` | Isolated Ring-3 Driver Domains | `abanto-driver-api`, `abanto-kernel-abi`, `abanto-ipc-protocol` | `abanto-os-api`, `abanto-gui-api`, OS, GUI, `abanto-kernel` |
| `abanto-cli` | Independent Headless Shell / Recovery | `abanto-os-api`, `abanto-kernel-abi`, `abanto-ipc-protocol` | `abanto-gui-api`, `ASUTRA-GUI`, `abanto-kernel` internals |
| `asutra-gui` | **`asutra-gui.aui`** *(Ring-3 GPU-native; OS-integrated & Direct Kernel)* | `abanto-gui-api`, `abanto-ipc-protocol`, optional `abanto-kernel-abi` (`backend-direct-kernel`), optional `abanto-os-api` (`backend-os-adapter`) | `abanto-kernel` internals, **unconditional** `abanto-os-api` or `abanto-os` |

All 10 manifests and Mode 4 OS-independence (`--no-default-features --features backend-direct-kernel`) are verified automatically by `tools/build/verify-phase1.py`.
