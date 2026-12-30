# Strict Independence Architecture — ABANTO-KERNEL (AK) v9.0

ABANTO V9 enforces strict compile-time dependency boundaries across **one unified kernel (`abanto-kernel.akb`)** and **two independent Ring-3 systems (`abanto-os.aos`, `asutra-gui.aui`)** inside one monorepo:

| Component | Artifact / Role | Allowed Dependencies | Forbidden Dependencies |
| --- | --- | --- | --- |
| `auk-ipc-protocol` | IPC Wire Contract (`core`) | None (`core` only) | Everything else |
| `auk-kernel-abi` | Ring-0 ABI Contract | `auk-ipc-protocol` | `auk-os-api`, `auk-gui-api`, OS, GUI, CLI |
| `auk-driver-api` | Isolated Driver Contract | `auk-kernel-abi`, `auk-ipc-protocol` | `auk-os-api`, `auk-gui-api`, OS, GUI, `abanto-kernel` |
| `auk-os-api` | Ring-3 OS Contract | `auk-kernel-abi`, `auk-ipc-protocol` | `auk-gui-api`, `ASUTRA-GUI`, `abanto-kernel` |
| `auk-gui-api` | Ring-3 GUI Contract | `auk-ipc-protocol` | `abanto-kernel`, `abanto-os` internals |
| `abanto-kernel` | **`abanto-kernel.akb`** *(Ring-0, `#![no_std]`, Zero Heap)* | `auk-kernel-abi`, `auk-ipc-protocol`, `auk-driver-api` | `auk-os-api`, `auk-gui-api`, OS, GUI, CLI, apps, `alloc`, `std` |
| `abanto-os` | **`abanto-os.aos`** *(Ring-3, runs WITHOUT GUI)* | `auk-os-api`, `auk-kernel-abi`, `auk-ipc-protocol`, `auk-driver-api` | `auk-gui-api`, `ASUTRA-GUI`, `abanto-kernel` internals |
| `abanto-drivers` | Isolated Ring-3 Driver Domains | `auk-driver-api`, `auk-kernel-abi`, `auk-ipc-protocol` | `auk-os-api`, `auk-gui-api`, OS, GUI, `abanto-kernel` |
| `abanto-cli` | Independent Headless Shell / Recovery | `auk-os-api`, `auk-kernel-abi`, `auk-ipc-protocol` | `auk-gui-api`, `ASUTRA-GUI`, `abanto-kernel` internals |
| `asutra-gui` | **`asutra-gui.aui`** *(Ring-3 GPU-native; OS-integrated & Direct Kernel)* | `auk-gui-api`, `auk-ipc-protocol`, optional `auk-kernel-abi` (`backend-direct-kernel`), optional `auk-os-api` (`backend-os-adapter`) | `abanto-kernel` internals, **unconditional** `auk-os-api` or `abanto-os` |

All 10 manifests and Mode 4 OS-independence (`--no-default-features --features backend-direct-kernel`) are verified automatically by `tools/build/verify-phase1.py`.
