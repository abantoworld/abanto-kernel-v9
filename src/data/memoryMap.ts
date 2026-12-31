export type ArchKey = 'x86_64' | 'aarch64' | 'riscv64';
export type BootPersonality = 'cli_mode1' | 'gui_mode3' | 'direct_mode4';

export type ProtectionRing = 'Ring-0' | 'Ring-3 OS' | 'Ring-3 CLI' | 'Ring-3 GUI' | 'Ring-3 Driver' | 'Ring-3 App';

export interface MemorySegment {
  id: string;
  label: string;
  virtRange: string;
  physRange: string;
  sizeLabel: string;
  permissions: 'R+X' | 'R' | 'R+W' | 'MMIO' | 'RX/RW';
  ring: ProtectionRing;
  space: 'higher-half' | 'physical';
  flexWeight: number;
  detail: string;
  sourcePath: string;
}

export interface ArchMemorySpec {
  id: ArchKey;
  name: string;
  isaLabel: string;
  rootRegister: string;
  pagingMode: string;
  granuleLabel: string;
  higherHalfBase: string;
  kernelPhysBase: string;
  kernelTextEntry: string;
  bootPtSize: string;
  bootStackSize: string;
  irqController: string;
  uartLabel: string;
  firmwareHandoff: string;
  linkerPath: string;
  uefiTarget: string | null;
  slots: {
    osPhys: string;
    guiPhys: string;
    appPhys: string;
    slotLimit: string;
  };
  segments: MemorySegment[];
}

export interface DomainNodeSpec {
  id: string;
  label: string;
  artifact: string;
  magic: string;
  ring: ProtectionRing;
  asidHint: string;
  rootIsolation: string;
  slotKey?: 'osPhys' | 'guiPhys' | 'appPhys';
  summary: string;
  zeroCopyRule: string;
  sourcePath: string;
}

export interface SpscRingSpec {
  id: string;
  name: string;
  driver: string;
  producerId: string;
  consumerId: string;
  capacity: string;
  payloadUnit: string;
  flagLabel: string;
  summary: string;
  sourcePath: string;
}

export interface GrantLifecycleStep {
  step: number;
  title: string;
  syscall: string;
  lenderState: string;
  borrowerState: string;
  copyBytes: string;
  detail: string;
}

export const ARCH_MEMORY_SPECS: Record<ArchKey, ArchMemorySpec> = {
  x86_64: {
    id: 'x86_64',
    name: 'x86_64',
    isaLabel: 'Intel / AMD 64-bit',
    rootRegister: 'CR3',
    pagingMode: '4-level / 5-level paging',
    granuleLabel: '4 KiB',
    higherHalfBase: '0xFFFF_FFFF_8000_0000',
    kernelPhysBase: '0x0010_0000',
    kernelTextEntry: '0xFFFF_FFFF_8011_0000',
    bootPtSize: '16 KiB',
    bootStackSize: '64 KiB',
    irqController: 'xAPIC (0xFEE0_0000)',
    uartLabel: 'COM1 (0x3F8)',
    firmwareHandoff: 'UEFI BOOTX64.EFI / Xen PVH',
    linkerPath: 'kernel/ABANTO-KERNEL/arch/x86_64/linker.ld',
    uefiTarget: 'x86_64-unknown-uefi',
    slots: {
      osPhys: '0x0200_0000',
      guiPhys: '0x0240_0000',
      appPhys: '0x0280_0000',
      slotLimit: '4 MiB each',
    },
    segments: [
      {
        id: 'x86-text',
        label: 'Kernel .text (Higher-Half)',
        virtRange: '0xFFFF_FFFF_8011_0000',
        physRange: '0x0011_0000',
        sizeLabel: '4K aligned',
        permissions: 'R+X',
        ring: 'Ring-0',
        space: 'higher-half',
        flexWeight: 2,
        detail: 'Strict W^X executable kernel code segment mapped via PML4[511] -> PDPT[510] -> 2 MiB identity/higher-half window.',
        sourcePath: 'kernel/ABANTO-KERNEL/arch/x86_64/linker.ld',
      },
      {
        id: 'x86-rodata',
        label: '.abanto.env8 & .rodata',
        virtRange: '0xFFFF_FFFF_8011_XXXX',
        physRange: '0x0011_XXXX',
        sizeLabel: '32 B env8 + RO',
        permissions: 'R',
        ring: 'Ring-0',
        space: 'higher-half',
        flexWeight: 1,
        detail: 'Read-only canonical 32-byte AKB8 envelope, constants, and Xen PVH note; write and execute bits strictly cleared.',
        sourcePath: 'contracts/kernel-abi/src/envelope8.rs',
      },
      {
        id: 'x86-data',
        label: '.data / .bss / Stack / Boot PT',
        virtRange: '0xFFFF_FFFF_801X_XXXX',
        physRange: '0x001X_XXXX',
        sizeLabel: '64 KiB + 16 KiB PT',
        permissions: 'R+W',
        ring: 'Ring-0',
        space: 'higher-half',
        flexWeight: 2,
        detail: 'Static zero-heap storage for PageGrantTable (64 entries), FastpathDoorbellTable (32 entries), boot stack, and 4 paging tables.',
        sourcePath: 'kernel/ABANTO-KERNEL/src/kernel_core/grants.rs',
      },
      {
        id: 'x86-boot',
        label: '.text.boot (PVH / Trampoline)',
        virtRange: '0x0010_0000 (1:1)',
        physRange: '0x0010_0000',
        sizeLabel: '64 KiB window',
        permissions: 'R+X',
        ring: 'Ring-0',
        space: 'physical',
        flexWeight: 1,
        detail: 'Low physical entry stub and BOOTX64.EFI CR3 transition trampoline (mov cr3, rax; jmp rcx; hlt).',
        sourcePath: 'boot-manager/src/bin/abanto_uefi.rs',
      },
      {
        id: 'x86-aos',
        label: 'abanto-os.aos Slot (AOS8)',
        virtRange: 'Isolated CR3 (ASID 1)',
        physRange: '0x0200_0000 – 0x023F_FFFF',
        sizeLabel: '4 MiB',
        permissions: 'RX/RW',
        ring: 'Ring-3 OS',
        space: 'physical',
        flexWeight: 2,
        detail: 'Independent Ring-3 OS domain slot. Absent in Mode 4 (DirectGuiMode); never shares writable pages with kernel.',
        sourcePath: 'kernel/ABANTO-KERNEL/src/hal/baremetal.rs',
      },
      {
        id: 'x86-aui',
        label: 'asutra-gui.aui Slot (AUI8)',
        virtRange: 'Isolated CR3 (ASID 2)',
        physRange: '0x0240_0000 – 0x027F_FFFF',
        sizeLabel: '4 MiB',
        permissions: 'RX/RW',
        ring: 'Ring-3 GUI',
        space: 'physical',
        flexWeight: 2,
        detail: 'Independent ASUTRA glass compositor domain. Communicates with GPU/Input via lock-free SPSC rings and FLAG_BORROWED grants.',
        sourcePath: 'gui/ASUTRA-GUI/src/direct_mode4.rs',
      },
      {
        id: 'x86-aep',
        label: 'hello-world.aep Slot (AEP8)',
        virtRange: 'Isolated CR3 (ASID 3)',
        physRange: '0x0280_0000 – 0x02BF_FFFF',
        sizeLabel: '4 MiB',
        permissions: 'RX/RW',
        ring: 'Ring-3 App',
        space: 'physical',
        flexWeight: 1,
        detail: 'Sandboxed AEP8 application verified against its 32-byte Aep8SandboxManifest before execution.',
        sourcePath: 'contracts/kernel-abi/src/aep8.rs',
      },
      {
        id: 'x86-mmio',
        label: 'xAPIC / Device MMIO',
        virtRange: 'Cap-scoped MMIO_MAP',
        physRange: '0xFEE0_0000+',
        sizeLabel: 'Bounded',
        permissions: 'MMIO',
        ring: 'Ring-3 Driver',
        space: 'physical',
        flexWeight: 1,
        detail: 'Uncached hardware register apertures mapped strictly via MMIO_MAP capability checks; revocable on driver quarantine.',
        sourcePath: 'kernel/ABANTO-KERNEL/src/hal/dma.rs',
      },
    ],
  },
  aarch64: {
    id: 'aarch64',
    name: 'AArch64',
    isaLabel: 'ARM64 VMSAv8',
    rootRegister: 'TTBR0_EL1 / TTBR1_EL1',
    pagingMode: 'VMSAv8 (4K/16K/64K aligned)',
    granuleLabel: '4 KiB (64K section)',
    higherHalfBase: '0xFFFF_0000_4008_0000',
    kernelPhysBase: '0x4008_0000',
    kernelTextEntry: '0xFFFF_0000_4009_0000',
    bootPtSize: '16 KiB',
    bootStackSize: '64 KiB',
    irqController: 'GIC (0x0800_0000 / 0x080A_0000)',
    uartLabel: 'PL011 UART',
    firmwareHandoff: 'UEFI BOOTAA64.EFI / DeviceTree',
    linkerPath: 'kernel/ABANTO-KERNEL/arch/aarch64/linker.ld',
    uefiTarget: 'aarch64-unknown-uefi',
    slots: {
      osPhys: '0x4200_0000',
      guiPhys: '0x4240_0000',
      appPhys: '0x4280_0000',
      slotLimit: '4 MiB each',
    },
    segments: [
      {
        id: 'arm-text',
        label: 'Kernel .text (Higher-Half)',
        virtRange: '0xFFFF_0000_4009_0000',
        physRange: '0x4009_0000',
        sizeLabel: '64K aligned',
        permissions: 'R+X',
        ring: 'Ring-0',
        space: 'higher-half',
        flexWeight: 2,
        detail: '64 KiB aligned W^X kernel text valid across 4 KiB, 16 KiB, and 64 KiB VMSAv8 translation granules.',
        sourcePath: 'kernel/ABANTO-KERNEL/arch/aarch64/linker.ld',
      },
      {
        id: 'arm-rodata',
        label: '.abanto.env8 & .rodata',
        virtRange: '0xFFFF_0000_4009_XXXX',
        physRange: '0x4009_XXXX',
        sizeLabel: '32 B env8 + RO',
        permissions: 'R',
        ring: 'Ring-0',
        space: 'higher-half',
        flexWeight: 1,
        detail: 'Read-only AKB8 envelope and immutable kernel descriptor tables protected by PXN/UXN bits.',
        sourcePath: 'kernel/ABANTO-KERNEL/src/arch/aarch64.rs',
      },
      {
        id: 'arm-data',
        label: '.data / .bss / Stack / Boot PT',
        virtRange: '0xFFFF_0000_400X_XXXX',
        physRange: '0x400X_XXXX',
        sizeLabel: '64 KiB + 16 KiB PT',
        permissions: 'R+W',
        ring: 'Ring-0',
        space: 'higher-half',
        flexWeight: 2,
        detail: 'Static zero-heap grant/doorbell tables, EL1 boot stack, and TTBR0/TTBR1 initial translation tables.',
        sourcePath: 'kernel/ABANTO-KERNEL/src/kernel_core/grants.rs',
      },
      {
        id: 'arm-boot',
        label: '.text.boot (EL2 -> EL1 Stub)',
        virtRange: '0x4008_0000 (1:1)',
        physRange: '0x4008_0000',
        sizeLabel: '64 KiB window',
        permissions: 'R+X',
        ring: 'Ring-0',
        space: 'physical',
        flexWeight: 1,
        detail: 'Drops cleanly from EL2 to EL1 after BOOTAA64.EFI dc civac cache clean and DAIF masking.',
        sourcePath: 'boot-manager/src/bin/abanto_uefi.rs',
      },
      {
        id: 'arm-aos',
        label: 'abanto-os.aos Slot (AOS8)',
        virtRange: 'Isolated TTBR0 (ASID 1)',
        physRange: '0x4200_0000 – 0x423F_FFFF',
        sizeLabel: '4 MiB',
        permissions: 'RX/RW',
        ring: 'Ring-3 OS',
        space: 'physical',
        flexWeight: 2,
        detail: 'Dedicated OS service address space with distinct ASID in TTBR0_EL1; skipped in Mode 4 OS-free boot.',
        sourcePath: 'kernel/ABANTO-KERNEL/src/hal/baremetal.rs',
      },
      {
        id: 'arm-aui',
        label: 'asutra-gui.aui Slot (AUI8)',
        virtRange: 'Isolated TTBR0 (ASID 2)',
        physRange: '0x4240_0000 – 0x427F_FFFF',
        sizeLabel: '4 MiB',
        permissions: 'RX/RW',
        ring: 'Ring-3 GUI',
        space: 'physical',
        flexWeight: 2,
        detail: 'Independent ASUTRA compositor domain consuming borrowed framebuffer grants with zero bounce copies.',
        sourcePath: 'gui/ASUTRA-GUI/src/direct_mode4.rs',
      },
      {
        id: 'arm-aep',
        label: 'hello-world.aep Slot (AEP8)',
        virtRange: 'Isolated TTBR0 (ASID 3)',
        physRange: '0x4280_0000 – 0x42BF_FFFF',
        sizeLabel: '4 MiB',
        permissions: 'RX/RW',
        ring: 'Ring-3 App',
        space: 'physical',
        flexWeight: 1,
        detail: 'AEP8 sandboxed application domain isolated by separate TTBR0 root and monotonic capability rights.',
        sourcePath: 'contracts/kernel-abi/src/aep8.rs',
      },
      {
        id: 'arm-mmio',
        label: 'GICv2/v3 Distributor & Redist',
        virtRange: 'Cap-scoped MMIO_MAP',
        physRange: '0x0800_0000 / 0x080A_0000',
        sizeLabel: 'Bounded',
        permissions: 'MMIO',
        ring: 'Ring-3 Driver',
        space: 'physical',
        flexWeight: 1,
        detail: 'ARM Generic Interrupt Controller apertures guarded by capability tokens and zero-copy IRQ_BIND handles.',
        sourcePath: 'boot-manager/src/uefi.rs',
      },
    ],
  },
  riscv64: {
    id: 'riscv64',
    name: 'RISC-V 64',
    isaLabel: 'RV64GC S-mode',
    rootRegister: 'satp',
    pagingMode: 'Sv39 / Sv48 / Sv57',
    granuleLabel: '4 KiB',
    higherHalfBase: '0xFFFF_FFC0_8020_0000',
    kernelPhysBase: '0x8020_0000',
    kernelTextEntry: '0xFFFF_FFC0_8020_1000',
    bootPtSize: '4 KiB',
    bootStackSize: '64 KiB',
    irqController: 'PLIC (0x0C00_0000)',
    uartLabel: 'NS16550A UART',
    firmwareHandoff: 'OpenSBI S-mode (0x8000_0000)',
    linkerPath: 'kernel/ABANTO-KERNEL/arch/riscv64/linker.ld',
    uefiTarget: null,
    slots: {
      osPhys: '0x8200_0000',
      guiPhys: '0x8240_0000',
      appPhys: '0x8280_0000',
      slotLimit: '4 MiB each',
    },
    segments: [
      {
        id: 'rv-text',
        label: 'Kernel .text (Higher-Half)',
        virtRange: '0xFFFF_FFC0_8020_1000',
        physRange: '0x8020_1000',
        sizeLabel: '4K aligned',
        permissions: 'R+X',
        ring: 'Ring-0',
        space: 'higher-half',
        flexWeight: 2,
        detail: 'Higher-half Sv39/Sv48/Sv57 supervisor executable code mapped cleanly after OpenSBI handoff.',
        sourcePath: 'kernel/ABANTO-KERNEL/arch/riscv64/linker.ld',
      },
      {
        id: 'rv-rodata',
        label: '.abanto.env8 & .rodata',
        virtRange: '0xFFFF_FFC0_8020_XXXX',
        physRange: '0x8020_XXXX',
        sizeLabel: '32 B env8 + RO',
        permissions: 'R',
        ring: 'Ring-0',
        space: 'higher-half',
        flexWeight: 1,
        detail: 'Read-only AKB8 envelope and static dispatch metadata protected by PTE W=0, X=0.',
        sourcePath: 'kernel/ABANTO-KERNEL/src/arch/riscv64.rs',
      },
      {
        id: 'rv-data',
        label: '.data / .bss / Stack / Boot PT',
        virtRange: '0xFFFF_FFC0_802X_XXXX',
        physRange: '0x802X_XXXX',
        sizeLabel: '64 KiB + 4 KiB PT',
        permissions: 'R+W',
        ring: 'Ring-0',
        space: 'higher-half',
        flexWeight: 2,
        detail: 'Zero-heap static arrays for kernel grants, doorbells, trap stack, and root Sv39 page table.',
        sourcePath: 'kernel/ABANTO-KERNEL/src/kernel_core/grants.rs',
      },
      {
        id: 'rv-boot',
        label: '.text.boot (OpenSBI S-mode Entry)',
        virtRange: '0x8020_0000 (1:1)',
        physRange: '0x8020_0000',
        sizeLabel: '4 KiB window',
        permissions: 'R+X',
        ring: 'Ring-0',
        space: 'physical',
        flexWeight: 1,
        detail: 'OpenSBI fw_dynamic jumps directly into S-mode at 0x8020_0000 with FDT pointer in a1.',
        sourcePath: 'kernel/ABANTO-KERNEL/arch/riscv64/linker.ld',
      },
      {
        id: 'rv-aos',
        label: 'abanto-os.aos Slot (AOS8)',
        virtRange: 'Isolated satp (ASID 1)',
        physRange: '0x8200_0000 – 0x823F_FFFF',
        sizeLabel: '4 MiB',
        permissions: 'RX/RW',
        ring: 'Ring-3 OS',
        space: 'physical',
        flexWeight: 2,
        detail: 'Independent Ring-3 OS services domain isolated via distinct satp ASID.',
        sourcePath: 'kernel/ABANTO-KERNEL/src/hal/baremetal.rs',
      },
      {
        id: 'rv-aui',
        label: 'asutra-gui.aui Slot (AUI8)',
        virtRange: 'Isolated satp (ASID 2)',
        physRange: '0x8240_0000 – 0x827F_FFFF',
        sizeLabel: '4 MiB',
        permissions: 'RX/RW',
        ring: 'Ring-3 GUI',
        space: 'physical',
        flexWeight: 2,
        detail: 'Independent ASUTRA GUI domain with zero OS dependency in DirectGuiMode (Mode 4).',
        sourcePath: 'gui/ASUTRA-GUI/src/direct_mode4.rs',
      },
      {
        id: 'rv-aep',
        label: 'hello-world.aep Slot (AEP8)',
        virtRange: 'Isolated satp (ASID 3)',
        physRange: '0x8280_0000 – 0x82BF_FFFF',
        sizeLabel: '4 MiB',
        permissions: 'RX/RW',
        ring: 'Ring-3 App',
        space: 'physical',
        flexWeight: 1,
        detail: 'Sandboxed AEP8 application running in its own user address space under satp.',
        sourcePath: 'contracts/kernel-abi/src/aep8.rs',
      },
      {
        id: 'rv-mmio',
        label: 'PLIC Interrupt Controller',
        virtRange: 'Cap-scoped MMIO_MAP',
        physRange: '0x0C00_0000+',
        sizeLabel: 'Bounded',
        permissions: 'MMIO',
        ring: 'Ring-3 Driver',
        space: 'physical',
        flexWeight: 1,
        detail: 'Platform-Level Interrupt Controller aperture bounded by MMIO_MAP and IRQ_BIND capability checks.',
        sourcePath: 'boot-manager/src/interrupts.rs',
      },
    ],
  },
};

export const DOMAIN_NODES: DomainNodeSpec[] = [
  {
    id: 'kernel',
    label: 'Kernel',
    artifact: 'abanto-kernel.akb',
    magic: 'AKB8',
    ring: 'Ring-0',
    asidHint: 'ASID 0 (Higher-Half)',
    rootIsolation: 'PageGrantTable (64) · FastpathDoorbellTable (32)',
    summary: 'Pure hybrid microkernel enforcing W^X paging, monotonic capability attenuation, exclusive FLAG_BORROWED ownership transfers, and 1-word SPSC doorbells.',
    zeroCopyRule: 'Zero memcpy / zero bounce buffers in Ring-0; only PTE ownership and doorbell counters cross the kernel boundary.',
    sourcePath: 'kernel/ABANTO-KERNEL/src/kernel_core/grants.rs',
  },
  {
    id: 'os',
    label: 'OS Services',
    artifact: 'abanto-os.aos',
    magic: 'AOS8',
    ring: 'Ring-3 OS',
    asidHint: 'ASID 1',
    rootIsolation: 'Isolated user root table (optional in Mode 4)',
    slotKey: 'osPhys',
    summary: 'Independent headless-capable OS layer providing FsClient (abanto://, usb0://), 0xAB80 Mesh transport, APKG, and apm live hot-swap/rollback.',
    zeroCopyRule: 'Exchanges network and storage descriptors through FLAG_BORROWED windows instead of copying payloads through Ring-0.',
    sourcePath: 'os/ABANTO-OS/src/lib.rs',
  },
  {
    id: 'cli',
    label: 'ABANTO CLI',
    artifact: 'abanto-cli (Headless Shell)',
    magic: 'CLI',
    ring: 'Ring-3 CLI',
    asidHint: 'Isolated user domain (no GUI)',
    rootIsolation: 'abanto-os-api + abanto-ipc-protocol only',
    summary: 'Independent zero-heap #![no_std] verb-target command shell supporting Normal, Administrative, Recovery, Debug, and Remote privilege modes with zero GUI dependency.',
    zeroCopyRule: 'Parses commands as zero-copy &[u8] slices (ParsedCommand) and dispatches via IPC endpoints to ABANTO-OS services.',
    sourcePath: 'cli/ABANTO-CLI/src/command.rs',
  },
  {
    id: 'gui',
    label: 'ASUTRA GUI',
    artifact: 'asutra-gui.aui',
    magic: 'AUI8',
    ring: 'Ring-3 GUI',
    asidHint: 'ASID 2',
    rootIsolation: 'Isolated user root table · DISPLAY_OWN lease',
    slotKey: 'guiPhys',
    summary: 'Independent glass compositor with lock-free ASBC frame publishing and direct kernel attachment (Mode 4) when abanto-os.aos is absent.',
    zeroCopyRule: 'Submits GPU commands over AsutraCommandRing and reads HID events directly from AsutraInputRing.',
    sourcePath: 'gui/ASUTRA-GUI/src/direct_mode4.rs',
  },
  {
    id: 'drivers',
    label: 'ADM8 Drivers',
    artifact: '*.adm (6 isolated modules)',
    magic: 'ADM8',
    ring: 'Ring-3 Driver',
    asidHint: 'ASID 4+',
    rootIsolation: 'Quarantine-capable DriverRegistry · DMA/MMIO caps',
    summary: 'Hardware drivers (abanto-gpu.adm, abanto-audio.adm, abanto-net.adm, abanto-usb.adm, abanto-input.adm, abantofs.adm/nvme) running strictly in Ring-3.',
    zeroCopyRule: 'Each driver operates on lock-free SPSC rings with IOMMU/capability-bounded DMA windows; faults trigger quarantine without crashing Ring-0.',
    sourcePath: 'drivers/ABANTO-DRIVERS/src/devices/mod.rs',
  },
  {
    id: 'app',
    label: 'Sandboxed App',
    artifact: 'hello-world.aep',
    magic: 'AEP8',
    ring: 'Ring-3 App',
    asidHint: 'ASID 3',
    rootIsolation: '32 B Aep8SandboxManifest · attenuated caps',
    slotKey: 'appPhys',
    summary: 'User application sandbox verified against its 32-byte AEP8 manifest. Runs on top of OS services (Mode 3) or directly with ASUTRA GUI (Mode 4).',
    zeroCopyRule: 'Passes FLAG_BORROWED buffers to AudioRing / GUI surfaces and wakes consumers via 1-word DoorbellRing.',
    sourcePath: 'contracts/kernel-abi/src/aep8.rs',
  },
];

export const SPSC_RINGS: SpscRingSpec[] = [
  {
    id: 'cmd-ring',
    name: 'AsutraCommandRing',
    driver: 'abanto-gpu.adm',
    producerId: 'gui',
    consumerId: 'drivers',
    capacity: '64 cmds',
    payloadUnit: 'GpuDrawCommand',
    flagLabel: 'LockFreeSpscIndex',
    summary: 'Direct Ring-3 command submission ring between asutra-gui.aui and abanto-gpu.adm backed by GOP / VirtIO-GPU scanout.',
    sourcePath: 'drivers/ABANTO-DRIVERS/src/devices/gpu_adm.rs',
  },
  {
    id: 'audio-ring',
    name: 'AsutraAudioRing',
    driver: 'abanto-audio.adm',
    producerId: 'app',
    consumerId: 'drivers',
    capacity: '64 frames',
    payloadUnit: 'AudioZeroCopyGrant (48 kHz stereo)',
    flagLabel: 'FLAG_BORROWED',
    summary: 'Exchanges capability-checked FLAG_BORROWED PCM page grants directly between audio producers and the Ring-3 audio driver.',
    sourcePath: 'drivers/ABANTO-DRIVERS/src/devices/audio_adm.rs',
  },
  {
    id: 'net-ring',
    name: 'AsutraNetRing',
    driver: 'abanto-net.adm',
    producerId: 'drivers',
    consumerId: 'os',
    capacity: '32 descs',
    payloadUnit: 'NetDmaFrameDesc (max 1514 B)',
    flagLabel: 'DMA_MAP + SPSC',
    summary: 'Bounded DMA TX/RX descriptor ring connecting VirtIO-Net / Ethernet / Wi-Fi driver to OS transport services with zero bounce copies.',
    sourcePath: 'drivers/ABANTO-DRIVERS/src/devices/net_virtio_adm.rs',
  },
  {
    id: 'input-ring',
    name: 'AsutraInputRing',
    driver: 'abanto-usb.adm / input',
    producerId: 'drivers',
    consumerId: 'gui',
    capacity: '64 events',
    payloadUnit: 'UsbHidEvent',
    flagLabel: 'LockFreeSpscIndex',
    summary: 'Streams normalized keyboard, mouse, and touch events directly from USB xHCI TRBs into the foreground INPUT_OWN consumer.',
    sourcePath: 'drivers/ABANTO-DRIVERS/src/devices/usb_xhci_adm.rs',
  },
];

export const GRANT_LIFECYCLE_STEPS: GrantLifecycleStep[] = [
  {
    step: 1,
    title: 'Lender Owns Page',
    syscall: 'Local Frame (Pre-grant)',
    lenderState: 'Mapped (R+W)',
    borrowerState: 'Unmapped',
    copyBytes: '0 B',
    detail: 'Producer domain holds exclusive write access to a granule-aligned physical frame prepared in static memory.',
  },
  {
    step: 2,
    title: 'Exclusive Borrow Grant',
    syscall: 'MemGrantCreate (FLAG_BORROWED)',
    lenderState: 'lender_unmapped = true',
    borrowerState: 'Cap Token Issued',
    copyBytes: '0 B',
    detail: 'Kernel records the grant in PageGrantTable (max 64) and suspends the lender mapping so two domains never alias writable memory.',
  },
  {
    step: 3,
    title: 'Zero-Copy Remap',
    syscall: 'SharedWindowMap',
    lenderState: 'Suspended',
    borrowerState: 'Mapped to Same phys_base',
    copyBytes: '0 B',
    detail: 'Borrower maps the exact same physical frame into its isolated CR3 / TTBR0 / satp table—no memcpy or bounce buffer executes.',
  },
  {
    step: 4,
    title: 'Fastpath Ring Wake',
    syscall: 'DoorbellRing (1-word)',
    lenderState: 'Suspended',
    borrowerState: 'Consumes SPSC Entry',
    copyBytes: '0 B',
    detail: 'FastpathDoorbellTable (max 32) signals the consumer across the lock-free SPSC index without copying payload bytes through Ring-0.',
  },
  {
    step: 5,
    title: 'Return & Reclaim',
    syscall: 'MemGrantReturn',
    lenderState: 'Mapped (Restored)',
    borrowerState: 'Unmapped & Revoked',
    copyBytes: '0 B',
    detail: 'Borrower releases the grant; kernel clears the borrower PTE and restores exclusive lender ownership deterministically.',
  },
];

export const ZERO_HEAP_GUARANTEES = [
  { label: 'No-std Crates', value: '11 / 11', note: 'Every workspace crate declares #![no_std]' },
  { label: 'Dynamic Heap (alloc::)', value: '0 hits', note: 'Zero alloc:: / Box / Vec across kernel, boot, OS, GUI, drivers' },
  { label: 'Copy / Bounce Tokens', value: '0 hits', note: 'No memcpy or bounce_buffer paths across IPC boundaries' },
  { label: 'PageGrantTable Cap', value: '64 slots', note: 'Static fixed-size array in Ring-0 grants.rs' },
  { label: 'FastpathDoorbell Cap', value: '32 slots', note: 'Static fixed-size array in Ring-0 grants.rs' },
  { label: 'MMIO Grant Cap', value: '32 slots', note: 'Static fixed-size array in hal/dma.rs' },
];

export type CliModeKey = 'Normal' | 'Administrative' | 'Recovery' | 'Debug' | 'Remote';

export interface CliVerbSpec {
  verb: string;
  sampleTarget: string;
  enumName: string;
  allowedModes: CliModeKey[];
  purpose: string;
}

export const CLI_MODES: CliModeKey[] = ['Normal', 'Administrative', 'Recovery', 'Debug', 'Remote'];

export const CLI_VERBS: CliVerbSpec[] = [
  { verb: 'status', sampleTarget: '', enumName: 'Status', allowedModes: ['Normal', 'Administrative', 'Recovery', 'Debug', 'Remote'], purpose: 'Kernel, OS, GUI, and architecture status summary' },
  { verb: 'ls', sampleTarget: 'abanto://', enumName: 'StoreList', allowedModes: ['Normal', 'Administrative', 'Recovery', 'Debug', 'Remote'], purpose: 'List catalog entries over abanto:// or usb0://' },
  { verb: 'cat', sampleTarget: 'usb0://info', enumName: 'StoreRead', allowedModes: ['Normal', 'Administrative', 'Recovery', 'Debug', 'Remote'], purpose: 'Read bytes from an AFS data stream' },
  { verb: 'store', sampleTarget: 'snapshots', enumName: 'Store', allowedModes: ['Normal', 'Administrative', 'Recovery', 'Debug', 'Remote'], purpose: 'Inspect AFS snapshots and journal generations' },
  { verb: 'db', sampleTarget: 'status', enumName: 'StoreDatabase', allowedModes: ['Normal', 'Administrative', 'Recovery', 'Debug', 'Remote'], purpose: 'Inspect or query the structured ABANTO store' },
  { verb: 'mkdir', sampleTarget: 'abanto://docs', enumName: 'StoreMakeCatalog', allowedModes: ['Normal', 'Administrative', 'Recovery', 'Remote'], purpose: 'Create a new AFS catalog container' },
  { verb: 'write', sampleTarget: 'abanto://a.txt', enumName: 'StoreWrite', allowedModes: ['Normal', 'Administrative', 'Recovery', 'Remote'], purpose: 'Write bytes to an AFS data stream' },
  { verb: 'rm', sampleTarget: 'abanto://old', enumName: 'StoreRemove', allowedModes: ['Normal', 'Administrative', 'Recovery', 'Remote'], purpose: 'Remove an AFS entry' },
  { verb: 'snap', sampleTarget: 'root', enumName: 'StoreSnapshot', allowedModes: ['Normal', 'Administrative', 'Recovery', 'Remote'], purpose: 'Create or seal an immutable AFS snapshot anchor' },
  { verb: 'diag', sampleTarget: 'tail', enumName: 'Diag', allowedModes: ['Administrative', 'Recovery', 'Debug', 'Remote'], purpose: 'Stream bounded Ring-0 recovery diagnostic entries' },
  { verb: 'domain', sampleTarget: 'list', enumName: 'Domain', allowedModes: ['Administrative', 'Recovery', 'Remote'], purpose: 'Inspect or control isolated protection domains' },
  { verb: 'service', sampleTarget: 'storage', enumName: 'Service', allowedModes: ['Administrative', 'Recovery', 'Remote'], purpose: 'Inspect or supervise ABANTO-OS services' },
  { verb: 'device', sampleTarget: 'scan', enumName: 'Device', allowedModes: ['Administrative', 'Recovery', 'Remote'], purpose: 'Enumerate or quarantine isolated ADM8 drivers' },
  { verb: 'apm', sampleTarget: 'swap aos8', enumName: 'PackageHotSwap', allowedModes: ['Administrative', 'Recovery'], purpose: 'Execute live apm hot-swap and rollback' },
  { verb: 'recover', sampleTarget: 'verify', enumName: 'Recover', allowedModes: ['Administrative', 'Recovery'], purpose: 'Run emergency recovery verification (no GUI)' },
  { verb: 'power', sampleTarget: 'reboot', enumName: 'Power', allowedModes: ['Administrative', 'Recovery'], purpose: 'Request controlled platform power transition' },
];

