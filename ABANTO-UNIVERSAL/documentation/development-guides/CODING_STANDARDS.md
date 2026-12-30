# Original Coding & Naming Standards (ABANTO v9.0)

1. **Originality**: Every type, constant, syscall ID, error code, and module layout is authored specifically for ABANTO Universal Kernel. Never copy source code or internal structures from Linux, Windows, macOS, BSD, or POSIX implementations.
2. **Prefix Convention**:
   - Public contract types & constants: `Abanto*` / `ABANTO_*`
   - AFS filesystem format: `Afs*` / `ABANTO_AFS_*`
   - Package manifest format: `AbantoPkg*` / `ABANTO_PKG_*`
   - Graphical compositor contracts: `ASUTRA` / `AbantoSurface*` / `AbantoWindow*`
3. **`#![no_std]` Mandatory**: Every contract crate, kernel module, and early driver must declare `#![no_std]` and contain zero references to `std::`.
4. **ABI Stability**: Wire structs use `#[repr(C)]` with explicit padding/alignment fields and compile-time size checks (`core::mem::size_of`). Any breaking layout change requires incrementing the contract's `*_MAJOR` version constant.
5. **Unsafe Discipline**: Every `unsafe` block must carry a `// SAFETY:` explanation detailing the exact hardware or invariant guarantee being upheld (`undocumented_unsafe_blocks = "deny"`).
6. **Honest Reporting**: Unimplemented features must explicitly state `NOT IMPLEMENTED` and name the roadmap phase responsible.
