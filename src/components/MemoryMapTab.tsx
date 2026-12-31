import { useEffect, useMemo, useState } from 'react';
import {
  ArrowRight,
  ChevronLeft,
  ChevronRight,
  FileCode2,
  Pause,
  Play,
  RotateCcw,
} from 'lucide-react';
import {
  ARCH_MEMORY_SPECS,
  CLI_MODES,
  CLI_VERBS,
  DOMAIN_NODES,
  GRANT_LIFECYCLE_STEPS,
  SPSC_RINGS,
  ZERO_HEAP_GUARANTEES,
  type ArchKey,
  type BootPersonality,
  type CliModeKey,
  type MemorySegment,
} from '../data/memoryMap';
import type { VerifyResponse } from '../types';

interface MemoryMapTabProps {
  verification: VerifyResponse | null;
  onOpenFile: (path: string) => void;
}

type InspectorSelection =
  | { kind: 'domain'; id: string }
  | { kind: 'ring'; id: string }
  | { kind: 'segment'; id: string };

const ARCH_ORDER: ArchKey[] = ['x86_64', 'aarch64', 'riscv64'];

function permTextClass(perm: MemorySegment['permissions']): string {
  switch (perm) {
    case 'R+X':
      return 'text-blue-700';
    case 'R':
      return 'text-emerald-700';
    case 'R+W':
      return 'text-amber-700';
    case 'MMIO':
      return 'text-red-700';
    case 'RX/RW':
      return 'text-slate-700';
  }
}

function ringFill(active: boolean, disabled?: boolean): string {
  if (disabled) return '#f8fafc';
  return active ? '#eff6ff' : '#ffffff';
}

function ringStroke(active: boolean, disabled?: boolean): string {
  if (disabled) return '#cbd5e1';
  return active ? '#1d4ed8' : '#cbd5e1';
}

export function MemoryMapTab({ verification, onOpenFile }: MemoryMapTabProps) {
  const [arch, setArch] = useState<ArchKey>('x86_64');
  const [bootMode, setBootMode] = useState<BootPersonality>('gui_mode3');
  const [flowRunning, setFlowRunning] = useState(true);
  const [grantStepIndex, setGrantStepIndex] = useState(2);
  const [autoStepping, setAutoStepping] = useState(false);
  const [selection, setSelection] = useState<InspectorSelection>({ kind: 'domain', id: 'kernel' });
  const [cliMode, setCliMode] = useState<CliModeKey>('Administrative');
  const [cliInput, setCliInput] = useState('service storage');

  const archSpec = ARCH_MEMORY_SPECS[arch];
  const isMode1 = bootMode === 'cli_mode1';
  const isMode4 = bootMode === 'direct_mode4';
  const guiDisabled = isMode1;
  const osDisabled = isMode4;
  const cliDisabled = isMode4;
  const currentStep = GRANT_LIFECYCLE_STEPS[grantStepIndex];

  useEffect(() => {
    if (!autoStepping) return;
    const id = window.setInterval(() => {
      setGrantStepIndex((prev) => (prev + 1) % GRANT_LIFECYCLE_STEPS.length);
    }, 1500);
    return () => window.clearInterval(id);
  }, [autoStepping]);

  const higherHalfSegments = useMemo(
    () => archSpec.segments.filter((s) => s.space === 'higher-half'),
    [archSpec],
  );
  const physicalSegments = useMemo(
    () => archSpec.segments.filter((s) => s.space === 'physical'),
    [archSpec],
  );

  const selectedDomain =
    selection.kind === 'domain'
      ? DOMAIN_NODES.find((d) => d.id === selection.id) ?? DOMAIN_NODES[0]
      : null;
  const selectedRing =
    selection.kind === 'ring' ? SPSC_RINGS.find((r) => r.id === selection.id) ?? null : null;
  const selectedSegment =
    selection.kind === 'segment'
      ? archSpec.segments.find((s) => s.id === selection.id) ?? null
      : null;

  const activeRingId = selection.kind === 'ring' ? selection.id : null;
  const activeDomainId = selection.kind === 'domain' ? selection.id : null;

  const liveChecksSummary = useMemo(() => {
    if (!verification) return null;
    const passCount = verification.checks.filter((c) => c.status === 'pass').length;
    const noStdCheck = verification.checks.find((c) => c.id === 'no_std_policy' || c.title.toLowerCase().includes('no_std'));
    const zcCheck = verification.checks.find((c) => c.title.toLowerCase().includes('zero-copy'));
    return {
      passCount,
      total: verification.checks.length,
      staticPassed: verification.static_passed,
      noStdPassed: noStdCheck?.status === 'pass',
      zeroCopyPassed: zcCheck?.status === 'pass',
    };
  }, [verification]);

  const cliParseResult = useMemo(() => {
    const trimmed = cliInput.trim();
    if (!trimmed) {
      return { ok: false as const, error: 'EmptyInput', detail: 'Input buffer contained only ASCII whitespace.' };
    }
    const splitIdx = trimmed.search(/[\s\t]/);
    const verbToken = splitIdx === -1 ? trimmed : trimmed.slice(0, splitIdx);
    const targetToken = splitIdx === -1 ? '' : trimmed.slice(splitIdx).trim();
    const spec = CLI_VERBS.find((v) => v.verb === verbToken);
    if (!spec) {
      return {
        ok: false as const,
        error: 'UnknownVerb',
        detail: `Verb "${verbToken}" is not part of the 16-verb ABANTO CLI grammar.`,
      };
    }
    if (!spec.allowedModes.includes(cliMode)) {
      return {
        ok: false as const,
        error: 'ModeDenied',
        detail: `CliMode::${cliMode} lacks authority for ${spec.enumName} (allowed: ${spec.allowedModes.join(', ')}).`,
      };
    }
    return { ok: true as const, spec, target: targetToken };
  }, [cliInput, cliMode]);

  const handleSelectArch = (next: ArchKey) => {
    setArch(next);
    if (selection.kind === 'segment') {
      const nextFirst = ARCH_MEMORY_SPECS[next].segments[0];
      if (nextFirst) {
        setSelection({ kind: 'segment', id: nextFirst.id });
      }
    }
  };

  return (
    <div className="space-y-8">
      {/* Header & Fast Control Toolbar */}
      <section className="flex flex-col lg:flex-row lg:items-end justify-between gap-4 pb-5 border-b border-slate-200">
        <div className="space-y-1.5">
          <p className="text-xs font-medium text-slate-500">
            Zero-Copy Pure Hybrid Kernel · #![no_std] · Static Pre-Allocated Memory
          </p>
          <h1 className="text-2xl sm:text-3xl font-semibold tracking-tight text-slate-900 [text-wrap:balance]">
            Virtual Memory Map & Architecture Visualizer
          </h1>
          <p className="text-sm text-slate-600 max-w-3xl">
            Inspect higher-half W^X paging, isolated Ring-3 protection domains, FLAG_BORROWED page
            grants, and lock-free SPSC rings across x86_64, AArch64, and RISC-V 64.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2 shrink-0">
          <div
            className="inline-flex items-center p-1 bg-slate-200/70 rounded-lg"
            role="group"
            aria-label="Target architecture"
          >
            {ARCH_ORDER.map((id) => {
              const active = arch === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => handleSelectArch(id)}
                  className={`px-3 py-1.5 text-xs font-medium rounded-md transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                    active
                      ? 'bg-white text-slate-900 shadow-xs'
                      : 'text-slate-600 hover:text-slate-900'
                  }`}
                >
                  {ARCH_MEMORY_SPECS[id].name}
                </button>
              );
            })}
          </div>

          <div
            className="inline-flex items-center p-1 bg-slate-200/70 rounded-lg"
            role="group"
            aria-label="Boot personality"
          >
            <button
              type="button"
              onClick={() => setBootMode('cli_mode1')}
              className={`px-3 py-1.5 text-xs font-medium rounded-md transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                isMode1
                  ? 'bg-white text-slate-900 shadow-xs'
                  : 'text-slate-600 hover:text-slate-900'
              }`}
            >
              Mode 1 (CLI)
            </button>
            <button
              type="button"
              onClick={() => setBootMode('gui_mode3')}
              className={`px-3 py-1.5 text-xs font-medium rounded-md transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                bootMode === 'gui_mode3'
                  ? 'bg-white text-slate-900 shadow-xs'
                  : 'text-slate-600 hover:text-slate-900'
              }`}
            >
              Mode 3 (OS + GUI)
            </button>
            <button
              type="button"
              onClick={() => setBootMode('direct_mode4')}
              className={`px-3 py-1.5 text-xs font-medium rounded-md transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                isMode4
                  ? 'bg-white text-slate-900 shadow-xs'
                  : 'text-slate-600 hover:text-slate-900'
              }`}
            >
              Mode 4 (OS-Free)
            </button>
          </div>
        </div>
      </section>

      {/* Architecture Key Facts Strip (single row, tabular numerals) */}
      <section className="grid grid-cols-2 lg:grid-cols-4 gap-4">
        <div className="bg-white border border-slate-200 rounded-lg px-4 py-3.5">
          <div className="text-xs text-slate-500">Higher-Half Base</div>
          <div className="mt-1 font-mono text-sm font-semibold text-slate-900 tabular-nums truncate">
            {archSpec.higherHalfBase}
          </div>
          <div className="mt-0.5 text-xs text-slate-500">{archSpec.pagingMode}</div>
        </div>
        <div className="bg-white border border-slate-200 rounded-lg px-4 py-3.5">
          <div className="text-xs text-slate-500">Kernel Physical Base</div>
          <div className="mt-1 font-mono text-sm font-semibold text-slate-900 tabular-nums">
            {archSpec.kernelPhysBase}
          </div>
          <div className="mt-0.5 text-xs text-slate-500">
            {archSpec.rootRegister} · {archSpec.granuleLabel}
          </div>
        </div>
        <div className="bg-white border border-slate-200 rounded-lg px-4 py-3.5">
          <div className="text-xs text-slate-500">Interrupt & Serial</div>
          <div className="mt-1 font-mono text-sm font-semibold text-slate-900 tabular-nums truncate">
            {archSpec.irqController}
          </div>
          <div className="mt-0.5 text-xs text-slate-500">{archSpec.uartLabel}</div>
        </div>
        <div className="bg-white border border-slate-200 rounded-lg px-4 py-3.5">
          <div className="text-xs text-slate-500">Firmware Entry</div>
          <div className="mt-1 text-sm font-semibold text-slate-900 truncate">
            {archSpec.firmwareHandoff}
          </div>
          <div className="mt-0.5 text-xs text-slate-500">
            {archSpec.bootStackSize} stack · {archSpec.bootPtSize} boot PT
          </div>
        </div>
      </section>

      {/* Primary Interactive Split: Zero-Copy Architecture Diagram + Inspector */}
      <section className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-stretch">
        <div className="lg:col-span-7 bg-white border border-slate-200 rounded-lg p-5 flex flex-col">
          <div className="flex flex-wrap items-center justify-between gap-3 pb-4 mb-4 border-b border-slate-100">
            <div>
              <h2 className="text-base font-semibold text-slate-900">
                Zero-Copy Domain & SPSC Ring Diagram
              </h2>
              <p className="text-xs text-slate-500 mt-0.5">
                Click any domain or ring to inspect its isolation boundary · 0 B copied through Ring-0
              </p>
            </div>
            <button
              type="button"
              onClick={() => setFlowRunning((v) => !v)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium bg-white border border-slate-300 text-slate-700 rounded-md hover:bg-slate-50 transition-colors whitespace-nowrap shrink-0 cursor-pointer"
            >
              {flowRunning ? <Pause className="w-3.5 h-3.5" /> : <Play className="w-3.5 h-3.5" />}
              {flowRunning ? 'Pause Flow' : 'Resume Flow'}
            </button>
          </div>

          <div className="w-full overflow-x-auto flex-1 flex items-center">
            <svg
              viewBox="0 0 720 420"
              className="w-full h-auto min-w-[600px] select-none"
              role="img"
              aria-label={`Interactive zero-copy architecture diagram for ${archSpec.name}`}
            >
              {/* Ring-3 Band Background */}
              <rect
                x="14"
                y="14"
                width="692"
                height="244"
                rx="8"
                fill="#f8fafc"
                stroke="#e2e8f0"
                strokeWidth="1"
              />
              <text
                x="28"
                y="34"
                fontSize="11"
                fontWeight="600"
                fill="#475569"
                fontFamily="Plus Jakarta Sans, sans-serif"
              >
                Ring-3 Isolated Protection Domains (Distinct {archSpec.rootRegister} Roots · No memcpy)
              </text>

              {/* Ring-0 Band Background */}
              <rect
                x="14"
                y="294"
                width="692"
                height="112"
                rx="8"
                fill="#f1f5f9"
                stroke="#cbd5e1"
                strokeWidth="1"
              />
              <text
                x="28"
                y="314"
                fontSize="11"
                fontWeight="600"
                fill="#334155"
                fontFamily="Plus Jakarta Sans, sans-serif"
              >
                Ring-0 Pure Hybrid Kernel ({archSpec.higherHalfBase})
              </text>

              {/* Zero-copy SPSC ring paths between Ring-3 domains */}
              {/* AsutraCommandRing: GUI -> Drivers */}
              <path
                d="M 304 94 C 344 94, 344 108, 396 108"
                fill="none"
                stroke={guiDisabled ? '#cbd5e1' : activeRingId === 'cmd-ring' ? '#1d4ed8' : '#2563eb'}
                strokeWidth={activeRingId === 'cmd-ring' && !guiDisabled ? '3' : '2'}
                strokeDasharray={guiDisabled ? '3 5' : '6 6'}
                className={flowRunning && !guiDisabled ? 'zc-flow-active' : undefined}
              />
              {/* AsutraInputRing: Drivers -> GUI */}
              <path
                d="M 396 140 C 344 140, 344 128, 304 128"
                fill="none"
                stroke={guiDisabled ? '#cbd5e1' : activeRingId === 'input-ring' ? '#047857' : '#059669'}
                strokeWidth={activeRingId === 'input-ring' && !guiDisabled ? '3' : '2'}
                strokeDasharray={guiDisabled ? '3 5' : '6 6'}
                className={flowRunning && !guiDisabled ? 'zc-flow-active' : undefined}
              />
              {/* AsutraAudioRing: App -> Drivers */}
              <path
                d="M 304 206 C 350 206, 350 170, 396 170"
                fill="none"
                stroke={activeRingId === 'audio-ring' ? '#b45309' : '#d97706'}
                strokeWidth={activeRingId === 'audio-ring' ? '3' : '2'}
                strokeDasharray="6 6"
                className={flowRunning ? 'zc-flow-active' : undefined}
              />
              {/* AsutraNetRing: Drivers -> OS (routed cleanly around CLI/App; faded in Mode 4) */}
              <path
                d="M 480 198 L 480 248 L 22 248 L 22 106 L 30 106"
                fill="none"
                stroke={osDisabled ? '#cbd5e1' : activeRingId === 'net-ring' ? '#1d4ed8' : '#475569'}
                strokeWidth={activeRingId === 'net-ring' && !osDisabled ? '3' : '1.75'}
                strokeDasharray={osDisabled ? '3 5' : '6 6'}
                className={flowRunning && !osDisabled ? 'zc-flow-active' : undefined}
              />
              {/* IPC line between OS and Independent CLI (never touches GUI) */}
              <line
                x1="92"
                y1="150"
                x2="92"
                y2="168"
                stroke={cliDisabled ? '#cbd5e1' : '#334155'}
                strokeWidth="1.75"
                strokeDasharray={cliDisabled ? '3 4' : '4 3'}
              />

              {/* Doorbell control lines from Ring-0 to Ring-3 */}
              <line
                x1="92"
                y1="328"
                x2="92"
                y2="236"
                stroke={osDisabled ? '#e2e8f0' : '#94a3b8'}
                strokeWidth="1.25"
                strokeDasharray="3 4"
              />
              <line x1="226" y1="328" x2="226" y2="236" stroke="#94a3b8" strokeWidth="1.25" strokeDasharray="3 4" />
              <line x1="544" y1="328" x2="544" y2="198" stroke="#94a3b8" strokeWidth="1.25" strokeDasharray="3 4" />

              {/* Domain: OS (abanto-os.aos) */}
              <g
                onClick={() => setSelection({ kind: 'domain', id: 'os' })}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelection({ kind: 'domain', id: 'os' });
                  }
                }}
              >
                <rect
                  x="30"
                  y="62"
                  width="124"
                  height="88"
                  rx="6"
                  fill={ringFill(activeDomainId === 'os', osDisabled)}
                  stroke={ringStroke(activeDomainId === 'os', osDisabled)}
                  strokeWidth={activeDomainId === 'os' ? '2' : '1'}
                  strokeDasharray={osDisabled ? '4 4' : undefined}
                />
                <text
                  x="42"
                  y="83"
                  fontSize="11"
                  fontWeight="600"
                  fill={osDisabled ? '#94a3b8' : '#0f172a'}
                  fontFamily="Plus Jakarta Sans, sans-serif"
                >
                  OS Services
                </text>
                <text
                  x="42"
                  y="100"
                  fontSize="10.5"
                  fill={osDisabled ? '#94a3b8' : '#334155'}
                  fontFamily="JetBrains Mono, monospace"
                >
                  abanto-os.aos
                </text>
                <text
                  x="42"
                  y="118"
                  fontSize="9.5"
                  fill={osDisabled ? '#94a3b8' : '#64748b'}
                  fontFamily="JetBrains Mono, monospace"
                >
                  {osDisabled ? 'Unloaded (Mode 4)' : `Slot ${archSpec.slots.osPhys}`}
                </text>
                <text
                  x="42"
                  y="136"
                  fontSize="9.5"
                  fill={osDisabled ? '#94a3b8' : '#1e40af'}
                  fontFamily="JetBrains Mono, monospace"
                >
                  AOS8 · ASID 1
                </text>
              </g>

              {/* Domain: CLI (abanto-cli — independent headless shell, zero GUI dependency) */}
              <g
                onClick={() => setSelection({ kind: 'domain', id: 'cli' })}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelection({ kind: 'domain', id: 'cli' });
                  }
                }}
              >
                <rect
                  x="30"
                  y="168"
                  width="124"
                  height="68"
                  rx="6"
                  fill={ringFill(activeDomainId === 'cli', cliDisabled)}
                  stroke={ringStroke(activeDomainId === 'cli', cliDisabled)}
                  strokeWidth={activeDomainId === 'cli' ? '2' : '1'}
                  strokeDasharray={cliDisabled ? '4 4' : undefined}
                />
                <text
                  x="42"
                  y="188"
                  fontSize="11"
                  fontWeight="600"
                  fill={cliDisabled ? '#94a3b8' : '#0f172a'}
                  fontFamily="Plus Jakarta Sans, sans-serif"
                >
                  ABANTO CLI
                </text>
                <text
                  x="42"
                  y="204"
                  fontSize="10.5"
                  fill={cliDisabled ? '#94a3b8' : '#334155'}
                  fontFamily="JetBrains Mono, monospace"
                >
                  abanto-cli
                </text>
                <text
                  x="42"
                  y="222"
                  fontSize="9.5"
                  fill={cliDisabled ? '#94a3b8' : '#1e40af'}
                  fontFamily="JetBrains Mono, monospace"
                >
                  {cliDisabled ? 'No OS (Mode 4)' : 'No GUI · 16 verbs'}
                </text>
              </g>

              {/* Domain: GUI (asutra-gui.aui) */}
              <g
                onClick={() => setSelection({ kind: 'domain', id: 'gui' })}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelection({ kind: 'domain', id: 'gui' });
                  }
                }}
              >
                <rect
                  x="176"
                  y="62"
                  width="128"
                  height="88"
                  rx="6"
                  fill={ringFill(activeDomainId === 'gui', guiDisabled)}
                  stroke={ringStroke(activeDomainId === 'gui', guiDisabled)}
                  strokeWidth={activeDomainId === 'gui' ? '2' : '1'}
                  strokeDasharray={guiDisabled ? '4 4' : undefined}
                />
                <text
                  x="188"
                  y="84"
                  fontSize="11"
                  fontWeight="600"
                  fill={guiDisabled ? '#94a3b8' : '#0f172a'}
                  fontFamily="Plus Jakarta Sans, sans-serif"
                >
                  ASUTRA GUI
                </text>
                <text
                  x="188"
                  y="101"
                  fontSize="10.5"
                  fill={guiDisabled ? '#94a3b8' : '#334155'}
                  fontFamily="JetBrains Mono, monospace"
                >
                  asutra-gui.aui
                </text>
                <text
                  x="188"
                  y="119"
                  fontSize="9.5"
                  fill={guiDisabled ? '#94a3b8' : '#64748b'}
                  fontFamily="JetBrains Mono, monospace"
                >
                  {guiDisabled ? 'Disabled (Mode 1)' : `Slot ${archSpec.slots.guiPhys}`}
                </text>
                <text
                  x="188"
                  y="137"
                  fontSize="9.5"
                  fill={guiDisabled ? '#94a3b8' : '#1e40af'}
                  fontFamily="JetBrains Mono, monospace"
                >
                  AUI8 · ASID 2
                </text>
              </g>

              {/* Domain: App (hello-world.aep) */}
              <g
                onClick={() => setSelection({ kind: 'domain', id: 'app' })}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelection({ kind: 'domain', id: 'app' });
                  }
                }}
              >
                <rect
                  x="176"
                  y="168"
                  width="128"
                  height="68"
                  rx="6"
                  fill={ringFill(activeDomainId === 'app')}
                  stroke={ringStroke(activeDomainId === 'app')}
                  strokeWidth={activeDomainId === 'app' ? '2' : '1'}
                />
                <text
                  x="188"
                  y="188"
                  fontSize="11"
                  fontWeight="600"
                  fill="#0f172a"
                  fontFamily="Plus Jakarta Sans, sans-serif"
                >
                  Sandboxed App
                </text>
                <text
                  x="188"
                  y="204"
                  fontSize="10.5"
                  fill="#334155"
                  fontFamily="JetBrains Mono, monospace"
                >
                  hello-world.aep
                </text>
                <text
                  x="188"
                  y="222"
                  fontSize="9.5"
                  fill="#1e40af"
                  fontFamily="JetBrains Mono, monospace"
                >
                  AEP8 · {archSpec.slots.appPhys}
                </text>
              </g>

              {/* Domain: ADM8 Drivers */}
              <g
                onClick={() => setSelection({ kind: 'domain', id: 'drivers' })}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelection({ kind: 'domain', id: 'drivers' });
                  }
                }}
              >
                <rect
                  x="396"
                  y="62"
                  width="294"
                  height="136"
                  rx="6"
                  fill={ringFill(activeDomainId === 'drivers')}
                  stroke={ringStroke(activeDomainId === 'drivers')}
                  strokeWidth={activeDomainId === 'drivers' ? '2' : '1'}
                />
                <text
                  x="410"
                  y="84"
                  fontSize="11"
                  fontWeight="600"
                  fill="#0f172a"
                  fontFamily="Plus Jakarta Sans, sans-serif"
                >
                  Isolated ADM8 Drivers (Ring-3 · ASID 4+)
                </text>
                <text
                  x="410"
                  y="108"
                  fontSize="10"
                  fill="#1e293b"
                  fontFamily="JetBrains Mono, monospace"
                >
                  abanto-gpu.adm · GOP / VirtIO-GPU
                </text>
                <text
                  x="410"
                  y="128"
                  fontSize="10"
                  fill="#1e293b"
                  fontFamily="JetBrains Mono, monospace"
                >
                  abanto-usb.adm · xHCI HID + Input
                </text>
                <text
                  x="410"
                  y="148"
                  fontSize="10"
                  fill="#1e293b"
                  fontFamily="JetBrains Mono, monospace"
                >
                  abanto-audio.adm · 48 kHz PCM SPSC
                </text>
                <text
                  x="410"
                  y="168"
                  fontSize="10"
                  fill="#1e293b"
                  fontFamily="JetBrains Mono, monospace"
                >
                  abanto-net.adm · VirtIO-Net DMA
                </text>
                <text
                  x="410"
                  y="186"
                  fontSize="9.5"
                  fill="#64748b"
                  fontFamily="JetBrains Mono, monospace"
                >
                  abantofs.adm · NVMe AFS-ULTIMA v25
                </text>
              </g>

              {/* Clickable SPSC Ring Labels */}
              <g
                onClick={() => setSelection({ kind: 'ring', id: 'cmd-ring' })}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelection({ kind: 'ring', id: 'cmd-ring' });
                  }
                }}
              >
                <rect
                  x="308"
                  y="68"
                  width="82"
                  height="26"
                  rx="4"
                  fill={activeRingId === 'cmd-ring' ? '#dbeafe' : '#ffffff'}
                  stroke={activeRingId === 'cmd-ring' ? '#1d4ed8' : '#bfdbfe'}
                />
                <text
                  x="349"
                  y="84"
                  textAnchor="middle"
                  fontSize="9"
                  fontWeight="600"
                  fill="#1e3a8a"
                  fontFamily="JetBrains Mono, monospace"
                >
                  CmdRing · 64
                </text>
              </g>

              <g
                onClick={() => setSelection({ kind: 'ring', id: 'input-ring' })}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelection({ kind: 'ring', id: 'input-ring' });
                  }
                }}
              >
                <rect
                  x="308"
                  y="120"
                  width="82"
                  height="26"
                  rx="4"
                  fill={activeRingId === 'input-ring' ? '#d1fae5' : '#ffffff'}
                  stroke={activeRingId === 'input-ring' ? '#047857' : '#a7f3d0'}
                />
                <text
                  x="349"
                  y="136"
                  textAnchor="middle"
                  fontSize="9"
                  fontWeight="600"
                  fill="#065f46"
                  fontFamily="JetBrains Mono, monospace"
                >
                  InputRing · 64
                </text>
              </g>

              <g
                onClick={() => setSelection({ kind: 'ring', id: 'audio-ring' })}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelection({ kind: 'ring', id: 'audio-ring' });
                  }
                }}
              >
                <rect
                  x="308"
                  y="174"
                  width="82"
                  height="26"
                  rx="4"
                  fill={activeRingId === 'audio-ring' ? '#fef3c7' : '#ffffff'}
                  stroke={activeRingId === 'audio-ring' ? '#b45309' : '#fde68a'}
                />
                <text
                  x="349"
                  y="190"
                  textAnchor="middle"
                  fontSize="9"
                  fontWeight="600"
                  fill="#92400e"
                  fontFamily="JetBrains Mono, monospace"
                >
                  AudioRing · 64
                </text>
              </g>

              <g
                onClick={() => setSelection({ kind: 'ring', id: 'net-ring' })}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelection({ kind: 'ring', id: 'net-ring' });
                  }
                }}
              >
                <rect
                  x="320"
                  y="236"
                  width="112"
                  height="20"
                  rx="4"
                  fill={osDisabled ? '#f8fafc' : activeRingId === 'net-ring' ? '#dbeafe' : '#ffffff'}
                  stroke={osDisabled ? '#cbd5e1' : activeRingId === 'net-ring' ? '#1d4ed8' : '#cbd5e1'}
                />
                <text
                  x="376"
                  y="249"
                  textAnchor="middle"
                  fontSize="9"
                  fontWeight="600"
                  fill={osDisabled ? '#94a3b8' : '#1e293b'}
                  fontFamily="JetBrains Mono, monospace"
                >
                  NetRing · 32 DMA
                </text>
              </g>

              {/* Ring-0 Kernel Node */}
              <g
                onClick={() => setSelection({ kind: 'domain', id: 'kernel' })}
                className="cursor-pointer"
                role="button"
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    setSelection({ kind: 'domain', id: 'kernel' });
                  }
                }}
              >
                <rect
                  x="30"
                  y="328"
                  width="660"
                  height="64"
                  rx="6"
                  fill={ringFill(activeDomainId === 'kernel')}
                  stroke={ringStroke(activeDomainId === 'kernel')}
                  strokeWidth={activeDomainId === 'kernel' ? '2' : '1'}
                />
                <text
                  x="46"
                  y="352"
                  fontSize="12"
                  fontWeight="600"
                  fill="#0f172a"
                  fontFamily="JetBrains Mono, monospace"
                >
                  abanto-kernel.akb (AKB8)
                </text>
                <text
                  x="46"
                  y="374"
                  fontSize="10"
                  fill="#475569"
                  fontFamily="JetBrains Mono, monospace"
                >
                  PageGrantTable (64) · FLAG_BORROWED exclusive remap · FastpathDoorbellTable (32) · 0 B Ring-0 payload copy
                </text>
              </g>

              {/* Doorbell label on boundary */}
              <text
                x="360"
                y="279"
                textAnchor="middle"
                fontSize="10"
                fontWeight="500"
                fill="#475569"
                fontFamily="JetBrains Mono, monospace"
              >
                1-Word Fastpath Doorbells & Capability Page Grants (No Payload Copy)
              </text>
            </svg>
          </div>
        </div>

        {/* Right-Hand Contextual Inspector */}
        <aside className="lg:col-span-5 bg-white border border-slate-200 rounded-lg p-5 flex flex-col justify-between gap-6">
          <div className="space-y-4">
            <div className="pb-3 border-b border-slate-100">
              <div className="text-xs text-slate-500">
                {selectedDomain
                  ? `${selectedDomain.ring} · ${selectedDomain.magic}`
                  : selectedRing
                    ? `Lock-Free SPSC Ring · ${selectedRing.flagLabel}`
                    : selectedSegment
                      ? `${selectedSegment.ring} · ${selectedSegment.space === 'higher-half' ? 'Higher-Half Virtual' : 'Physical Space'}`
                      : 'Inspector'}
              </div>
              <h3 className="mt-1 text-lg font-semibold text-slate-900">
                {selectedDomain
                  ? `${selectedDomain.label} — ${selectedDomain.artifact}`
                  : selectedRing
                    ? selectedRing.name
                    : selectedSegment
                      ? selectedSegment.label
                      : 'Select an element'}
              </h3>
            </div>

            {selectedDomain && (
              <div className="space-y-4 text-sm">
                <p className="text-slate-600 leading-relaxed">{selectedDomain.summary}</p>
                <dl className="grid grid-cols-1 gap-3 pt-2 border-t border-slate-100">
                  <div>
                    <dt className="text-xs text-slate-500">Address Space Isolation</dt>
                    <dd className="mt-0.5 font-mono text-xs text-slate-900">
                      {archSpec.rootRegister} · {selectedDomain.asidHint}
                    </dd>
                  </div>
                  {selectedDomain.slotKey && (
                    <div>
                      <dt className="text-xs text-slate-500">Physical Load Slot ({archSpec.name})</dt>
                      <dd className="mt-0.5 font-mono text-xs text-slate-900 tabular-nums">
                        {archSpec.slots[selectedDomain.slotKey]} ({archSpec.slots.slotLimit})
                      </dd>
                    </div>
                  )}
                  <div>
                    <dt className="text-xs text-slate-500">Protection Mechanism</dt>
                    <dd className="mt-0.5 font-mono text-xs text-slate-900">
                      {selectedDomain.rootIsolation}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-xs text-slate-500">Zero-Copy Guarantee</dt>
                    <dd className="mt-0.5 text-xs text-slate-700 leading-relaxed">
                      {selectedDomain.zeroCopyRule}
                    </dd>
                  </div>
                </dl>
              </div>
            )}

            {selectedRing && (
              <div className="space-y-4 text-sm">
                <p className="text-slate-600 leading-relaxed">{selectedRing.summary}</p>
                <dl className="grid grid-cols-2 gap-3 pt-2 border-t border-slate-100">
                  <div>
                    <dt className="text-xs text-slate-500">Ring Depth</dt>
                    <dd className="mt-0.5 font-mono text-xs font-semibold text-slate-900 tabular-nums">
                      {selectedRing.capacity}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-xs text-slate-500">Driver Module</dt>
                    <dd className="mt-0.5 font-mono text-xs text-slate-900">{selectedRing.driver}</dd>
                  </div>
                  <div className="col-span-2">
                    <dt className="text-xs text-slate-500">Payload / Grant Unit</dt>
                    <dd className="mt-0.5 font-mono text-xs text-slate-900">
                      {selectedRing.payloadUnit}
                    </dd>
                  </div>
                  <div className="col-span-2">
                    <dt className="text-xs text-slate-500">Zero-Copy Path</dt>
                    <dd className="mt-0.5 inline-flex items-center gap-1.5 font-mono text-xs text-blue-700">
                      <span>{selectedRing.producerId}</span>
                      <ArrowRight className="w-3.5 h-3.5" />
                      <span>{selectedRing.consumerId}</span>
                      <span className="text-slate-400">·</span>
                      <span>0 B bounce copy</span>
                    </dd>
                  </div>
                </dl>
              </div>
            )}

            {selectedSegment && (
              <div className="space-y-4 text-sm">
                <p className="text-slate-600 leading-relaxed">{selectedSegment.detail}</p>
                <dl className="grid grid-cols-1 gap-3 pt-2 border-t border-slate-100">
                  <div>
                    <dt className="text-xs text-slate-500">Virtual Address</dt>
                    <dd className="mt-0.5 font-mono text-xs font-semibold text-slate-900 tabular-nums">
                      {selectedSegment.virtRange}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-xs text-slate-500">Physical Address</dt>
                    <dd className="mt-0.5 font-mono text-xs text-slate-900 tabular-nums">
                      {selectedSegment.physRange}
                    </dd>
                  </div>
                  <div className="grid grid-cols-2 gap-3">
                    <div>
                      <dt className="text-xs text-slate-500">W^X Flags</dt>
                      <dd className={`mt-0.5 font-mono text-xs font-semibold ${permTextClass(selectedSegment.permissions)}`}>
                        {selectedSegment.permissions}
                      </dd>
                    </div>
                    <div>
                      <dt className="text-xs text-slate-500">Span / Alignment</dt>
                      <dd className="mt-0.5 font-mono text-xs text-slate-900 tabular-nums">
                        {selectedSegment.sizeLabel}
                      </dd>
                    </div>
                  </div>
                </dl>
              </div>
            )}
          </div>

          <div className="pt-4 border-t border-slate-100 flex items-center justify-between gap-3">
            <span className="font-mono text-xs text-slate-500 truncate">
              {selectedDomain?.sourcePath ?? selectedRing?.sourcePath ?? selectedSegment?.sourcePath}
            </span>
            <button
              type="button"
              onClick={() => {
                const target =
                  selectedDomain?.sourcePath ??
                  selectedRing?.sourcePath ??
                  selectedSegment?.sourcePath ??
                  archSpec.linkerPath;
                onOpenFile(target);
              }}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium bg-slate-900 text-white rounded-md hover:bg-slate-800 transition-colors whitespace-nowrap shrink-0 cursor-pointer"
            >
              <FileCode2 className="w-3.5 h-3.5" />
              Open Source
            </button>
          </div>
        </aside>
      </section>

      {/* FLAG_BORROWED Grant Lifecycle Stepper */}
      <section className="bg-white border border-slate-200 rounded-lg p-5 space-y-5">
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div>
            <h2 className="text-base font-semibold text-slate-900">
              FLAG_BORROWED Exclusive Grant Flow
            </h2>
            <p className="text-xs text-slate-500 mt-0.5">
              Zero-copy ownership transfer verified in kernel_core/grants.rs (0 bytes copied at every stage)
            </p>
          </div>
          <div className="flex items-center gap-1.5 shrink-0">
            <button
              type="button"
              onClick={() => setGrantStepIndex((i) => Math.max(0, i - 1))}
              disabled={grantStepIndex === 0}
              aria-label="Previous grant step"
              className="p-1.5 rounded-md border border-slate-300 text-slate-700 hover:bg-slate-50 disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
            >
              <ChevronLeft className="w-4 h-4" />
            </button>
            <button
              type="button"
              onClick={() => setAutoStepping((v) => !v)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium border border-slate-300 rounded-md text-slate-700 hover:bg-slate-50 whitespace-nowrap cursor-pointer"
            >
              {autoStepping ? <Pause className="w-3.5 h-3.5" /> : <Play className="w-3.5 h-3.5" />}
              {autoStepping ? 'Stop' : 'Auto Step'}
            </button>
            <button
              type="button"
              onClick={() => setGrantStepIndex((i) => Math.min(GRANT_LIFECYCLE_STEPS.length - 1, i + 1))}
              disabled={grantStepIndex === GRANT_LIFECYCLE_STEPS.length - 1}
              aria-label="Next grant step"
              className="p-1.5 rounded-md border border-slate-300 text-slate-700 hover:bg-slate-50 disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
            >
              <ChevronRight className="w-4 h-4" />
            </button>
            <button
              type="button"
              onClick={() => {
                setAutoStepping(false);
                setGrantStepIndex(0);
              }}
              aria-label="Reset grant flow"
              className="p-1.5 rounded-md border border-slate-300 text-slate-700 hover:bg-slate-50 cursor-pointer"
            >
              <RotateCcw className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-5 gap-2">
          {GRANT_LIFECYCLE_STEPS.map((st, idx) => {
            const active = idx === grantStepIndex;
            const past = idx < grantStepIndex;
            return (
              <button
                key={st.step}
                type="button"
                onClick={() => {
                  setAutoStepping(false);
                  setGrantStepIndex(idx);
                }}
                className={`text-left p-3 rounded-md border transition-colors cursor-pointer ${
                  active
                    ? 'border-blue-700 bg-blue-50/60'
                    : past
                      ? 'border-slate-200 bg-slate-50 hover:border-slate-300'
                      : 'border-slate-200 bg-white hover:border-slate-300'
                }`}
              >
                <div className="font-mono text-xs text-slate-500 tabular-nums">0{st.step}</div>
                <div className="mt-1 text-xs font-semibold text-slate-900">{st.title}</div>
                <div className="mt-0.5 font-mono text-[11px] text-slate-600 truncate">
                  {st.syscall}
                </div>
              </button>
            );
          })}
        </div>

        <div className="grid grid-cols-1 md:grid-cols-4 gap-4 pt-3 border-t border-slate-100 text-xs">
          <div className="md:col-span-2">
            <div className="text-slate-500">Stage Detail</div>
            <p className="mt-1 text-sm text-slate-700 leading-relaxed">{currentStep.detail}</p>
          </div>
          <div>
            <div className="text-slate-500">Lender / Borrower PTE</div>
            <div className="mt-1 font-mono text-slate-900">{currentStep.lenderState}</div>
            <div className="mt-0.5 font-mono text-blue-700">{currentStep.borrowerState}</div>
          </div>
          <div>
            <div className="text-slate-500">Payload Bytes Copied</div>
            <div className="mt-1 font-mono text-base font-semibold text-emerald-700 tabular-nums">
              {currentStep.copyBytes}
            </div>
            <div className="mt-0.5 text-slate-500">Zero bounce buffer</div>
          </div>
        </div>
      </section>

      {/* Dual-Column Virtual & Physical Memory Map */}
      <section className="space-y-4">
        <div className="flex flex-col sm:flex-row sm:items-baseline justify-between gap-2">
          <h2 className="text-lg font-semibold text-slate-900">
            {archSpec.name} Virtual & Physical Memory Layout
          </h2>
          <button
            type="button"
            onClick={() => onOpenFile(archSpec.linkerPath)}
            className="text-xs font-mono text-blue-700 hover:underline self-start sm:self-auto cursor-pointer"
          >
            {archSpec.linkerPath}
          </button>
        </div>

        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          <div className="bg-white border border-slate-200 rounded-lg p-5 space-y-3">
            <div className="flex items-baseline justify-between pb-2 border-b border-slate-100">
              <h3 className="text-sm font-semibold text-slate-900">
                Higher-Half Kernel Space (Strict W^X)
              </h3>
              <span className="font-mono text-xs text-slate-500 tabular-nums">
                {archSpec.higherHalfBase}
              </span>
            </div>
            <div className="divide-y divide-slate-100">
              {higherHalfSegments.map((seg) => {
                const selected = selection.kind === 'segment' && selection.id === seg.id;
                return (
                  <button
                    key={seg.id}
                    type="button"
                    onClick={() => setSelection({ kind: 'segment', id: seg.id })}
                    className={`w-full text-left py-3 px-3 rounded-md transition-colors flex flex-col sm:flex-row sm:items-center justify-between gap-2 cursor-pointer ${
                      selected ? 'bg-blue-50' : 'hover:bg-slate-50'
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="text-sm font-medium text-slate-900 truncate">{seg.label}</div>
                      <div className="mt-0.5 font-mono text-xs text-slate-500 tabular-nums">
                        {seg.virtRange}
                      </div>
                    </div>
                    <div className="flex items-center gap-3 shrink-0 font-mono text-xs tabular-nums">
                      <span className="text-slate-500">{seg.sizeLabel}</span>
                      <span className={`font-semibold ${permTextClass(seg.permissions)}`}>
                        {seg.permissions}
                      </span>
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="bg-white border border-slate-200 rounded-lg p-5 space-y-3">
            <div className="flex items-baseline justify-between pb-2 border-b border-slate-100">
              <h3 className="text-sm font-semibold text-slate-900">
                Physical RAM, HW_SLOTS & MMIO
              </h3>
              <span className="font-mono text-xs text-slate-500 tabular-nums">
                Base {archSpec.kernelPhysBase}
              </span>
            </div>
            <div className="divide-y divide-slate-100">
              {physicalSegments.map((seg) => {
                const selected = selection.kind === 'segment' && selection.id === seg.id;
                const osSkipped = isMode4 && seg.ring === 'Ring-3 OS';
                return (
                  <button
                    key={seg.id}
                    type="button"
                    onClick={() => setSelection({ kind: 'segment', id: seg.id })}
                    className={`w-full text-left py-3 px-3 rounded-md transition-colors flex flex-col sm:flex-row sm:items-center justify-between gap-2 cursor-pointer ${
                      selected ? 'bg-blue-50' : 'hover:bg-slate-50'
                    } ${osSkipped ? 'opacity-55' : ''}`}
                  >
                    <div className="min-w-0">
                      <div className="text-sm font-medium text-slate-900 truncate">
                        {seg.label}
                        {osSkipped ? ' (Skipped in Mode 4)' : ''}
                      </div>
                      <div className="mt-0.5 font-mono text-xs text-slate-500 tabular-nums">
                        {seg.physRange}
                      </div>
                    </div>
                    <div className="flex items-center gap-3 shrink-0 font-mono text-xs tabular-nums">
                      <span className="text-slate-500">{seg.sizeLabel}</span>
                      <span className={`font-semibold ${permTextClass(seg.permissions)}`}>
                        {seg.permissions}
                      </span>
                    </div>
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      </section>

      {/* SPSC Rings Specification Table & Zero-Heap Guarantees */}
      <section className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
        <div className="lg:col-span-8 bg-white border border-slate-200 rounded-lg overflow-x-auto">
          <div className="px-5 py-4 border-b border-slate-200 flex items-baseline justify-between gap-2">
            <h2 className="text-base font-semibold text-slate-900">
              Lock-Free SPSC Shared Rings
            </h2>
            <span className="text-xs text-slate-500">Click a row to highlight its flow path</span>
          </div>
          <table className="w-full text-left border-collapse text-sm">
            <thead>
              <tr className="border-b border-slate-200 bg-slate-50 text-xs font-medium text-slate-600">
                <th className="py-3 px-4 whitespace-nowrap">Ring Struct</th>
                <th className="py-3 px-4 whitespace-nowrap">Driver</th>
                <th className="py-3 px-4 whitespace-nowrap">Capacity</th>
                <th className="py-3 px-4">Synchronization / Grant</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {SPSC_RINGS.map((ring) => {
                const selected = selection.kind === 'ring' && selection.id === ring.id;
                return (
                  <tr
                    key={ring.id}
                    onClick={() => setSelection({ kind: 'ring', id: ring.id })}
                    className={`cursor-pointer transition-colors ${
                      selected ? 'bg-blue-50' : 'hover:bg-slate-50'
                    }`}
                  >
                    <td className="py-3 px-4 font-mono text-xs font-medium text-slate-900 whitespace-nowrap">
                      {ring.name}
                    </td>
                    <td className="py-3 px-4 font-mono text-xs text-slate-600 whitespace-nowrap">
                      {ring.driver}
                    </td>
                    <td className="py-3 px-4 font-mono text-xs text-slate-900 whitespace-nowrap tabular-nums">
                      {ring.capacity}
                    </td>
                    <td className="py-3 px-4 font-mono text-xs text-blue-700">{ring.flagLabel}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>

        <div className="lg:col-span-4 bg-white border border-slate-200 rounded-lg p-5 space-y-4">
          <div className="pb-3 border-b border-slate-100">
            <h2 className="text-base font-semibold text-slate-900">
              Zero-Heap (#![no_std]) Bounds
            </h2>
            {liveChecksSummary ? (
              <p className="mt-0.5 text-xs text-emerald-700">
                Static audit: {liveChecksSummary.passCount}/{liveChecksSummary.total} passed
                {liveChecksSummary.noStdPassed ? ' · #![no_std] verified' : ''}
                {liveChecksSummary.zeroCopyPassed ? ' · zero-copy verified' : ''}
              </p>
            ) : (
              <p className="mt-0.5 text-xs text-slate-500">
                Pre-allocated compile-time arrays (zero alloc::)
              </p>
            )}
          </div>
          <dl className="divide-y divide-slate-100 text-xs">
            {ZERO_HEAP_GUARANTEES.map((item) => (
              <div key={item.label} className="py-2.5 flex items-baseline justify-between gap-4">
                <div className="min-w-0">
                  <dt className="font-medium text-slate-900">{item.label}</dt>
                  <dd className="text-slate-500 mt-0.5">{item.note}</dd>
                </div>
                <dd className="font-mono font-semibold text-slate-900 whitespace-nowrap tabular-nums shrink-0">
                  {item.value}
                </dd>
              </div>
            ))}
          </dl>
        </div>
      </section>

      {/* Independent ABANTO-CLI Grammar & Mode Gate Sandbox */}
      <section className="bg-white border border-slate-200 rounded-lg p-5 space-y-4">
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 pb-3 border-b border-slate-100">
          <div>
            <h2 className="text-base font-semibold text-slate-900">
              Independent ABANTO-CLI Mode Gate Tester
            </h2>
            <p className="text-xs text-slate-500 mt-0.5">
              Zero GUI dependency · Mirrors parse_command() from cli/ABANTO-CLI/src/command.rs
            </p>
          </div>
          <button
            type="button"
            onClick={() => onOpenFile('cli/ABANTO-CLI/src/command.rs')}
            className="text-xs font-mono text-blue-700 hover:underline self-start sm:self-auto cursor-pointer"
          >
            cli/ABANTO-CLI/src/command.rs
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div
            className="inline-flex flex-wrap items-center p-1 bg-slate-100 rounded-lg"
            role="group"
            aria-label="CLI privilege mode"
          >
            {CLI_MODES.map((m) => (
              <button
                key={m}
                type="button"
                onClick={() => setCliMode(m)}
                className={`px-3 py-1.5 text-xs font-medium rounded-md transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                  cliMode === m ? 'bg-white text-slate-900 shadow-xs' : 'text-slate-600 hover:text-slate-900'
                }`}
              >
                {m}
              </button>
            ))}
          </div>

          <input
            type="text"
            value={cliInput}
            onChange={(e) => setCliInput(e.target.value)}
            placeholder="e.g. ls abanto:// or power reboot"
            aria-label="ABANTO CLI command input"
            className="flex-1 min-w-[220px] px-3 py-2 text-xs font-mono bg-slate-50 border border-slate-300 rounded-md text-slate-900 focus:outline-none focus:ring-2 focus:ring-blue-600/30 focus:border-blue-600"
          />
        </div>

        <div className="px-4 py-3 rounded-md border border-slate-200 bg-slate-50 text-xs font-mono flex flex-col sm:flex-row sm:items-center justify-between gap-2">
          {cliParseResult.ok ? (
            <>
              <div className="text-emerald-800">
                Ok(ParsedCommand {'{'} verb: AbantoVerb::{cliParseResult.spec.enumName}, target: &quot;{cliParseResult.target}&quot; {'}'})
              </div>
              <span className="text-slate-600 font-sans shrink-0">{cliParseResult.spec.purpose}</span>
            </>
          ) : (
            <>
              <div className="text-red-700">Err(CliError::{cliParseResult.error})</div>
              <span className="text-slate-600 font-sans">{cliParseResult.detail}</span>
            </>
          )}
        </div>

        <div className="flex flex-wrap gap-1.5">
          {CLI_VERBS.map((item) => {
            const allowed = item.allowedModes.includes(cliMode);
            const fullCmd = item.sampleTarget ? `${item.verb} ${item.sampleTarget}` : item.verb;
            return (
              <button
                key={item.verb}
                type="button"
                onClick={() => setCliInput(fullCmd)}
                className={`px-2.5 py-1 text-xs font-mono rounded border transition-colors whitespace-nowrap cursor-pointer ${
                  allowed
                    ? 'bg-white border-slate-200 text-slate-800 hover:border-blue-600 hover:text-blue-700'
                    : 'bg-slate-50 border-slate-200 text-slate-400 hover:border-red-300 hover:text-red-700'
                }`}
              >
                {item.verb}
              </button>
            );
          })}
        </div>
      </section>
    </div>
  );
}
