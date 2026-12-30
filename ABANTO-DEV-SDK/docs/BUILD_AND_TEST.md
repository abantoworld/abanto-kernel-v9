# Build & Test Instructions (Real PC)

Because this browser-hosted workspace does not have `rustc`, `cargo`, or `qemu-system-x86_64` installed, run compilation and unit tests on a Linux, WSL2, or macOS machine.

## 1. Install Toolchain

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup toolchain install nightly --component rust-src llvm-tools-preview clippy rustfmt
```

## 2. Run Static Audit

```bash
python3 tools/verify-sdk.py
```

## 3. Run Unit & Compatibility Tests

```bash
HOST_TRIPLE="$(rustc -vV | awk '/^host:/ {print $2}')"
cargo test --workspace --target "${HOST_TRIPLE}"
```

## 4. Cross-Check `#![no_std]` Crates for Bare-Metal Targets

```bash
cargo +nightly check -Z build-std=core,compiler_builtins \
  -Z build-std-features=compiler-builtins-mem \
  --target ../ABANTO-UNIVERSAL/tools/build/targets/x86_64-abanto-none.json \
  -p abanto-core-sdk -p abanto-app-sdk -p abanto-gui-sdk -p abanto-driver-sdk \
  -p example-hello-world -p example-hello-gui -p example-sample-driver \
  -p abanto-sdk-compat-suite
```

Or run everything via `./tools/test-on-pc.sh`.
