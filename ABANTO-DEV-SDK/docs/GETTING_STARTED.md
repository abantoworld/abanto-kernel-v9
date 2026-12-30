# Getting Started with `abanto-dev`

## Side-by-Side Layout

Place both repositories in the same directory:

```text
workspace/
├── ABANTO-UNIVERSAL/
└── ABANTO-DEV-SDK/
```

## Common CLI Commands

```bash
# Inspect linked ABI / contract versions and magic tags
cargo run -p abanto-dev -- abi-info

# Check installed workstation toolchain (rustc, cargo, rustup, qemu, python3)
cargo run -p abanto-dev -- doctor

# Scaffold a new project inside ABANTO-DEV-SDK/examples/ (so relative SDK paths resolve)
cargo run -p abanto-dev -- new app my-console-app examples
cargo run -p abanto-dev -- new gui my-window-app examples
cargo run -p abanto-dev -- new driver my-hid-driver examples

# Audit a Cargo.toml to ensure zero private kernel/OS/GUI/CLI dependencies
cargo run -p abanto-dev -- check-manifest examples/hello-world/Cargo.toml
```

If you scaffold a project outside `ABANTO-DEV-SDK/examples/`, update its `Cargo.toml` dependency path to point to your local `ABANTO-DEV-SDK/sdk/*` folder.
