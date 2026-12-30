# SDK Architecture & Layering Rules

`ABANTO-DEV-SDK` sits strictly above the public contract layer of `ABANTO-UNIVERSAL`:

```text
  examples/hello-world        examples/hello-gui        examples/sample-driver
          |                           |                           |
     abanto-app-sdk                 abanto-gui-sdk                abanto-driver-sdk
          \                           |                           /
           +--------------------- abanto-core-sdk ------------------+
                                      |
          Versioned ABANTO-UNIVERSAL/contracts/* (v1.0.0 ONLY)
     (ipc-protocol · kernel-abi · os-api · gui-api · driver-api)
```

- **Host tooling boundary**: `cli/abanto-dev` runs exclusively on a developer workstation (`std` permitted) and is never referenced by any `#![no_std]` crate.
- **Headless boundary**: `abanto-app-sdk`, `hello-world`, and `template-app` have zero dependency on `abanto-gui-api` or `abanto-gui-sdk`.
- **Transport abstraction**: All SDK runtime interactions pass through `AbantoTransport`, allowing deterministic loopback unit testing on a host PC while live kernel syscalls are still under development.
