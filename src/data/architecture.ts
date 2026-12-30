export interface RoadmapPhase {
  phase: string;
  title: string;
  deliverables: string;
  status: 'Authored (Static Check)' | 'Not Implemented';
}

export interface ContractSpec {
  crateName: string;
  version: string;
  path: string;
  dependencies: string;
  forbidden: string;
  summary: string;
  layouts: { typeName: string; size: string; alignment: string; purpose: string }[];
}

export interface IndependenceRule {
  component: string;
  allowed: string;
  forbidden: string;
  guarantee: string;
}

export const ROADMAP_PHASES: RoadmapPhase[] = [
  {
    phase: 'Phase 1',
    title: 'Project Foundation',
    deliverables: '80-directory repo, Rust workspace, 3 bare-metal target JSON specs, 5 original #![no_std] contracts, static auditor',
    status: 'Authored (Static Check)',
  },
  {
    phase: 'Phase 2',
    title: 'x86_64 Kernel',
    deliverables: 'Boot handoff, physical & virtual memory, allocator, interrupts, scheduler, basic IPC',
    status: 'Not Implemented',
  },
  {
    phase: 'Phase 3',
    title: 'Universal HAL',
    deliverables: 'CPU, Memory, Interrupt, Timer, DMA, PCI, Platform, and Device abstraction traits',
    status: 'Not Implemented',
  },
  {
    phase: 'Phase 4',
    title: 'Independent OS',
    deliverables: 'Process/service manager, ABANTO-VFS, original AFS journaling filesystem, TCP/IP/DNS, APKG package manager',
    status: 'Not Implemented',
  },
  {
    phase: 'Phase 5',
    title: 'Independent CLI',
    deliverables: 'Original shell, command interpreter, scripting engine, diagnostics, recovery console',
    status: 'Not Implemented',
  },
  {
    phase: 'Phase 6',
    title: 'Independent GUI',
    deliverables: 'ASUTRA display engine, 2D/3D renderer, compositor, floating/tiled window manager',
    status: 'Not Implemented',
  },
  {
    phase: 'Phase 7',
    title: 'Additional Architectures',
    deliverables: 'AArch64 (ARM64) and RISC-V 64 kernel backends',
    status: 'Not Implemented',
  },
  {
    phase: 'Phase 8',
    title: 'Universal Driver Expansion',
    deliverables: 'Isolated GPU, USB, NVMe, SATA, Wi-Fi, Ethernet, Bluetooth, Audio, HID drivers',
    status: 'Not Implemented',
  },
  {
    phase: 'Phase 9',
    title: 'Advanced Capabilities',
    deliverables: 'Distributed kernel mesh, formal verification, time-travel debugger, 3D desktop, ray tracing, XR',
    status: 'Not Implemented',
  },
];

export const INDEPENDENCE_RULES: IndependenceRule[] = [
  {
    component: 'abanto-kernel',
    allowed: 'abanto-kernel-abi, abanto-ipc-protocol, abanto-driver-api',
    forbidden: 'abanto-os-api, abanto-gui-api, ASUTRA-GUI, ABANTO-CLI',
    guarantee: 'Boots and recovers with zero OS UI or GUI dependency',
  },
  {
    component: 'abanto-os',
    allowed: 'abanto-os-api, abanto-kernel-abi, abanto-ipc-protocol, abanto-driver-api',
    forbidden: 'abanto-gui-api, ASUTRA-GUI, kernel internals',
    guarantee: 'Operates headless or in CLI-only deployments',
  },
  {
    component: 'abanto-cli',
    allowed: 'abanto-os-api, abanto-kernel-abi, abanto-ipc-protocol',
    forbidden: 'abanto-gui-api, ASUTRA-GUI, kernel internals',
    guarantee: 'Independent normal, admin, recovery, debug, remote shell',
  },
  {
    component: 'asutra-gui',
    allowed: 'abanto-gui-api, abanto-os-api, abanto-ipc-protocol',
    forbidden: 'abanto-kernel internals',
    guarantee: 'GUI crash cannot bring down kernel or OS services',
  },
  {
    component: 'abanto-drivers',
    allowed: 'abanto-driver-api, abanto-kernel-abi, abanto-ipc-protocol',
    forbidden: 'abanto-gui-api, private OS memory',
    guarantee: 'Fault-isolated driver domains with verified DMA windows',
  },
];

export const CONTRACT_SPECS: ContractSpec[] = [
  {
    crateName: 'abanto-ipc-protocol',
    version: '1.0.0',
    path: 'contracts/ipc-protocol/src/lib.rs',
    dependencies: 'None (core only)',
    forbidden: 'All other workspace crates',
    summary: 'Capability-gated message passing, request/reply correlation, version negotiation, queue policies, and zero-copy shared memory windows.',
    layouts: [
      { typeName: 'AbantoIpcHeader', size: '64 B', alignment: '8 B', purpose: 'Fixed envelope header (magic ABANTO9, version, endpoints, timeout, auth token)' },
      { typeName: 'AbantoSharedWindow', size: '32 B', alignment: '8 B', purpose: 'Page-aligned shared-memory grant descriptor' },
      { typeName: 'AbantoVersionOffer', size: '8 B', alignment: '2 B', purpose: 'Major/minor protocol version negotiation record' },
      { typeName: 'AbantoIpcEnvelope', size: '352 B', alignment: '8 B', purpose: 'Complete inline frame (header + 4 capability slots + 256 B payload)' },
    ],
  },
  {
    crateName: 'abanto-kernel-abi',
    version: '1.0.0',
    path: 'contracts/kernel-abi/src/lib.rs',
    dependencies: 'abanto-ipc-protocol',
    forbidden: 'abanto-os-api, abanto-gui-api, OS, GUI, CLI',
    summary: 'Multi-architecture boot descriptor, physical memory regions, syscall register frames, error codes, and monotonic capability rights.',
    layouts: [
      { typeName: 'AbantoBootDescriptor', size: '64 B', alignment: '8 B', purpose: 'Arch-neutral firmware handoff structure (magic ABANTOB, arch, boot mode, map)' },
      { typeName: 'AbantoMemoryRegion', size: '24 B', alignment: '8 B', purpose: 'Single physical memory map entry (start, length, kind, flags)' },
      { typeName: 'AbantoSyscallFrame', size: '72 B', alignment: '8 B', purpose: 'Fixed trap frame (id, 6 args, status return, aux word)' },
      { typeName: 'AbantoCapRights', size: '8 B', alignment: '8 B', purpose: 'Bitmask enforcing attenuation-only capability derivation' },
    ],
  },
  {
    crateName: 'abanto-driver-api',
    version: '1.0.0',
    path: 'contracts/driver-api/src/lib.rs',
    dependencies: 'abanto-kernel-abi, abanto-ipc-protocol',
    forbidden: 'abanto-os-api, abanto-gui-api, GUI',
    summary: 'Universal driver manifest, 16 device categories, isolated execution mode declaration, bounded DMA descriptors, and fault reporting.',
    layouts: [
      { typeName: 'AbantoDriverManifest', size: '32 B', alignment: '8 B', purpose: 'Loadable driver header (magic ABANTOD, API version, category, arch mask)' },
      { typeName: 'AbantoDmaBufferDesc', size: '32 B', alignment: '8 B', purpose: 'IOMMU/capability-bound DMA buffer description' },
      { typeName: 'AbantoDriverFaultReport', size: '24 B', alignment: '8 B', purpose: 'Crash containment event delivered to supervisor' },
    ],
  },
  {
    crateName: 'abanto-os-api',
    version: '1.0.0',
    path: 'contracts/os-api/src/lib.rs',
    dependencies: 'abanto-kernel-abi, abanto-ipc-protocol',
    forbidden: 'abanto-gui-api, ASUTRA-GUI, abanto-kernel',
    summary: 'Headless-first OS service registry, original ABANTO-VFS / AFS journaled filesystem metadata, transport socket enums, and APKG manifests.',
    layouts: [
      { typeName: 'AbantoVfsNodeMeta', size: '48 B', alignment: '8 B', purpose: 'Original AFS node metadata with journal generation counter' },
      { typeName: 'AbantoPkgHeader', size: '40 B', alignment: '8 B', purpose: 'Signed ABANTO package manifest header (magic APKG)' },
      { typeName: 'AbantoServiceRegistration', size: '24 B', alignment: '8 B', purpose: 'Role registration message for OS Service Manager' },
    ],
  },
  {
    crateName: 'abanto-gui-api',
    version: '1.0.0',
    path: 'contracts/gui-api/src/lib.rs',
    dependencies: 'abanto-ipc-protocol',
    forbidden: 'abanto-kernel-abi, abanto-kernel, abanto-os',
    summary: 'Independent ASUTRA compositor surface contract, normalized input events, and FPU-free fixed-point 16.16 spatial transforms.',
    layouts: [
      { typeName: 'AbantoSurfaceDesc', size: '56 B', alignment: '8 B', purpose: 'Surface geometry, pixel format, window mode, and shared frame buffer' },
      { typeName: 'AbantoInputEvent', size: '32 B', alignment: '8 B', purpose: 'Key, pointer, touch, gesture, and focus event record' },
      { typeName: 'AbantoSpatialTransform', size: '16 B', alignment: '4 B', purpose: 'Fixed-point 16.16 2D/3D spatial transform and opacity' },
    ],
  },
];

export const REAL_PC_COMMANDS = `tar -xzf abanto-universal-v9-phase1.tar.gz
cd ABANTO-UNIVERSAL

# 1. Run static structure & strict independence audit
python3 tools/build/verify-phase1.py

# 2. Install Rust nightly bare-metal components (if not already installed)
rustup toolchain install nightly --component rust-src llvm-tools-preview clippy rustfmt

# 3. Run host unit tests & multi-arch bare-metal cargo checks
chmod +x tools/build/check-on-pc.sh
./tools/build/check-on-pc.sh`;
