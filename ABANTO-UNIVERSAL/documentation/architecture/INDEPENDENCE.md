# Strict Independence Architecture

ABANTO Universal Kernel v9.0 enforces strict compile-time dependency boundaries:

| Component | Allowed Dependencies | Forbidden Dependencies |
| --- | --- | --- |
| `auk-ipc-protocol` | None (`core` only) | Everything else |
| `auk-kernel-abi` | `auk-ipc-protocol` | `auk-os-api`, `auk-gui-api`, OS, GUI, CLI |
| `auk-driver-api` | `auk-kernel-abi`, `auk-ipc-protocol` | `auk-os-api`, `auk-gui-api`, GUI |
| `auk-os-api` | `auk-kernel-abi`, `auk-ipc-protocol` | `auk-gui-api`, `ASUTRA-GUI` |
| `auk-gui-api` | `auk-ipc-protocol` | `abanto-kernel`, `abanto-os` internals |
| `abanto-kernel` | `auk-kernel-abi`, `auk-ipc-protocol`, `auk-driver-api` | `auk-os-api`, `auk-gui-api`, OS, GUI, CLI, apps |
| `abanto-os` | `auk-os-api`, `auk-kernel-abi`, `auk-ipc-protocol`, `auk-driver-api` | `auk-gui-api`, `ASUTRA-GUI`, `abanto-kernel` internals |
| `abanto-cli` | `auk-os-api`, `auk-kernel-abi`, `auk-ipc-protocol` | `auk-gui-api`, `ASUTRA-GUI`, `abanto-kernel` internals |
| `asutra-gui` | `auk-gui-api`, `auk-os-api`, `auk-ipc-protocol` | `abanto-kernel` internals |

These boundaries are checked automatically by `tools/build/verify-phase1.py`.
