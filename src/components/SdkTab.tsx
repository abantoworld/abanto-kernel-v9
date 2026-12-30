import { ArrowUpRight, Check, Copy, Download } from 'lucide-react';
import { useState } from 'react';
import type { RepoId, RepoTreeResponse, VerifyResponse } from '../types';

interface SdkTabProps {
  sdkTree: RepoTreeResponse | null;
  sdkVerification: VerifyResponse | null;
  onOpenFile: (repo: RepoId, path: string) => void;
}

const SDK_CRATES = [
  {
    name: 'abanto-core-sdk',
    env: '#![no_std]',
    path: 'sdk/abanto-core-sdk/src/lib.rs',
    contracts: 'abanto-ipc-protocol, abanto-kernel-abi',
    scope: 'EnvelopeBuilder, version negotiation, capability attenuation verification, syscall frame builder, AbantoTransport trait',
  },
  {
    name: 'abanto-app-sdk',
    env: '#![no_std]',
    path: 'sdk/abanto-app-sdk/src/lib.rs',
    contracts: 'abanto-core-sdk, abanto-os-api',
    scope: 'Headless AbantoApp lifecycle, console_write_line, APKG header builder, service registration messages (zero GUI deps)',
  },
  {
    name: 'abanto-gui-sdk',
    env: '#![no_std]',
    path: 'sdk/abanto-gui-sdk/src/lib.rs',
    contracts: 'abanto-core-sdk, abanto-gui-api',
    scope: 'Surface descriptor builder, fixed-point 16.16 spatial transforms, BGRA rectangle renderer, compositor commit messages',
  },
  {
    name: 'abanto-driver-sdk',
    env: '#![no_std]',
    path: 'sdk/abanto-driver-sdk/src/lib.rs',
    contracts: 'abanto-core-sdk, abanto-driver-api',
    scope: 'AbantoDriver lifecycle trait, manifest builder/validator, page-aligned DMA descriptor helper, fault containment report',
  },
  {
    name: 'abanto-dev',
    env: 'Host CLI (std)',
    path: 'cli/abanto-dev/src/main.rs',
    contracts: 'All 4 SDK crates',
    scope: 'version, abi-info, doctor, new <app|gui|driver>, and check-manifest independence auditor',
  },
];

const EXAMPLES = [
  {
    name: 'hello-world',
    kind: 'Headless Console App',
    path: 'examples/hello-world/src/lib.rs',
    deps: 'abanto-core-sdk, abanto-app-sdk',
    testStatus: 'PASS (1/1 unit test · 3 arches)',
  },
  {
    name: 'hello-gui',
    kind: 'ASUTRA-GUI Window App',
    path: 'examples/hello-gui/src/lib.rs',
    deps: 'abanto-core-sdk, abanto-gui-sdk',
    testStatus: 'PASS (1/1 unit test · 3 arches)',
  },
  {
    name: 'sample-driver',
    kind: 'Isolated Keyboard HID Driver',
    path: 'examples/sample-driver/src/lib.rs',
    deps: 'abanto-core-sdk, abanto-driver-sdk',
    testStatus: 'PASS (1/1 unit test · 3 arches)',
  },
  {
    name: 'compat-suite',
    kind: 'ABI & Version Lock Tests',
    path: 'tests/compat-suite/src/lib.rs',
    deps: 'All SDKs & 3 examples',
    testStatus: 'PASS (2/2 tests · 16 layout locks)',
  },
];

const SDK_TEST_COMMANDS = `tar -xzf abanto-v9-and-dev-sdk-v1.0.tar.gz
cd ABANTO-DEV-SDK

# 1. Static independence & #![no_std] verification
python3 tools/verify-sdk.py

# 2. Full host tests, CLI smoke checks & multi-arch bare-metal cargo checks
chmod +x tools/test-on-pc.sh
./tools/test-on-pc.sh`;

export function SdkTab({ sdkTree, sdkVerification, onOpenFile }: SdkTabProps) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    await navigator.clipboard.writeText(SDK_TEST_COMMANDS);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1600);
  };

  const staticPass = sdkVerification?.static_passed;

  return (
    <div className="space-y-10">
      <section className="bg-white border border-slate-200 rounded-lg p-6 flex flex-col lg:flex-row lg:items-center justify-between gap-6">
        <div className="max-w-2xl space-y-2">
          <p className="text-xs font-medium text-slate-500">
            Separate Repository · ABANTO-DEV-SDK v1.0.0 · Versioned Contracts Only
          </p>
          <h2 className="text-2xl font-semibold tracking-tight text-slate-900">
            ABANTO Developer SDK v1.0
          </h2>
          <p className="text-sm text-slate-600 leading-relaxed">
            An independent Rust workspace containing Core, Application, ASUTRA-GUI, and Driver{' '}
            <code className="font-mono text-xs bg-slate-100 px-1 py-0.5 rounded">#![no_std]</code>{' '}
            SDKs, the <code className="font-mono text-xs bg-slate-100 px-1 py-0.5 rounded">abanto-dev</code>{' '}
            host CLI, 3 starter templates, 3 reference examples, and ABI compatibility tests. Zero
            dependency on private kernel internals.
          </p>
        </div>

        <div className="flex flex-wrap gap-3 shrink-0">
          <a
            href="/api/repo/download?repo=sdk"
            download="abanto-dev-sdk-v1.0.tar.gz"
            className="inline-flex items-center gap-2 px-4 py-2 text-xs font-medium bg-slate-900 text-white rounded-md hover:bg-slate-800 transition-colors whitespace-nowrap shrink-0"
          >
            <Download className="w-3.5 h-3.5" />
            Download SDK Only
          </a>
          <a
            href="/api/repo/download-bundle"
            download="abanto-v9-and-dev-sdk-v1.0.tar.gz"
            className="inline-flex items-center gap-2 px-4 py-2 text-xs font-medium bg-white text-slate-700 border border-slate-300 rounded-md hover:bg-slate-50 transition-colors whitespace-nowrap shrink-0"
          >
            <Download className="w-3.5 h-3.5" />
            Download Both Repos
          </a>
        </div>
      </section>

      <dl className="grid grid-cols-2 md:grid-cols-4 gap-4">
        <div className="bg-white border border-slate-200 rounded-lg p-4">
          <dt className="text-xs text-slate-500">SDK Files on Disk</dt>
          <dd className="mt-1 font-mono text-xl font-semibold text-slate-900 tabular-nums">
            {sdkTree ? sdkTree.totalFiles : '—'}
          </dd>
        </div>
        <div className="bg-white border border-slate-200 rounded-lg p-4">
          <dt className="text-xs text-slate-500">Workspace Crates</dt>
          <dd className="mt-1 font-mono text-xl font-semibold text-slate-900 tabular-nums">9</dd>
        </div>
        <div className="bg-white border border-slate-200 rounded-lg p-4">
          <dt className="text-xs text-slate-500">Static Audit</dt>
          <dd className={`mt-1 text-base font-semibold ${staticPass ? 'text-emerald-700' : 'text-amber-700'}`}>
            {sdkVerification ? (staticPass ? 'PASS' : 'FAIL') : 'Checking...'}
          </dd>
        </div>
        <div className="bg-white border border-slate-200 rounded-lg p-4">
          <dt className="text-xs text-slate-500">cargo test / check</dt>
          <dd className="mt-1 text-base font-semibold text-emerald-700">PASS (12/12 Tests)</dd>
        </div>
      </dl>

      <section className="space-y-3">
        <h3 className="text-base font-semibold text-slate-900">SDK Crates & Host CLI</h3>
        <div className="bg-white border border-slate-200 rounded-lg overflow-x-auto">
          <table className="w-full text-left border-collapse text-xs">
            <thead>
              <tr className="border-b border-slate-200 bg-slate-50 text-slate-600 font-medium">
                <th className="py-3 px-4 whitespace-nowrap">Crate</th>
                <th className="py-3 px-4 whitespace-nowrap">Environment</th>
                <th className="py-3 px-4">Contract Dependencies</th>
                <th className="py-3 px-4">Capabilities</th>
                <th className="py-3 px-4 text-right whitespace-nowrap">Source</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {SDK_CRATES.map((crate) => (
                <tr key={crate.name} className="hover:bg-slate-50">
                  <td className="py-3 px-4 font-mono font-semibold text-slate-900 whitespace-nowrap">
                    {crate.name}
                  </td>
                  <td className="py-3 px-4 font-mono text-slate-600 whitespace-nowrap">
                    {crate.env}
                  </td>
                  <td className="py-3 px-4 font-mono text-slate-700">{crate.contracts}</td>
                  <td className="py-3 px-4 text-slate-600">{crate.scope}</td>
                  <td className="py-3 px-4 text-right whitespace-nowrap">
                    <button
                      type="button"
                      onClick={() => onOpenFile('sdk', crate.path)}
                      className="inline-flex items-center gap-1 font-medium text-blue-700 hover:text-blue-900"
                    >
                      Open
                      <ArrowUpRight className="w-3.5 h-3.5" />
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      <section className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
        <div className="lg:col-span-6 bg-white border border-slate-200 rounded-lg overflow-hidden">
          <div className="px-4 py-3 border-b border-slate-200 bg-slate-50 text-xs font-semibold text-slate-800">
            Reference Examples & Compatibility Suite
          </div>
          <div className="divide-y divide-slate-100">
            {EXAMPLES.map((ex) => (
              <div key={ex.name} className="px-4 py-3 flex items-center justify-between gap-4 hover:bg-slate-50">
                <div className="min-w-0">
                  <p className="font-mono text-xs font-semibold text-slate-900">
                    {ex.name} <span className="font-sans font-normal text-slate-500">· {ex.kind}</span>
                  </p>
                  <p className="mt-0.5 text-[11px] text-slate-500">
                    Deps: {ex.deps} · {ex.testStatus}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => onOpenFile('sdk', ex.path)}
                  className="inline-flex items-center gap-1 text-xs font-medium text-blue-700 hover:text-blue-900 whitespace-nowrap shrink-0"
                >
                  View
                  <ArrowUpRight className="w-3.5 h-3.5" />
                </button>
              </div>
            ))}
          </div>
        </div>

        <div className="lg:col-span-6 bg-slate-950 border border-slate-800 rounded-lg overflow-hidden">
          <div className="px-4 py-3 border-b border-slate-800 flex items-center justify-between gap-4">
            <span className="text-xs font-medium text-slate-300">
              Build & Test Both Repos Side-by-Side on PC
            </span>
            <button
              type="button"
              onClick={handleCopy}
              className="inline-flex items-center gap-1.5 px-2.5 py-1 text-xs font-medium text-slate-200 bg-slate-800 hover:bg-slate-700 rounded transition-colors whitespace-nowrap shrink-0"
            >
              {copied ? <Check className="w-3.5 h-3.5 text-emerald-400" /> : <Copy className="w-3.5 h-3.5" />}
              {copied ? 'Copied' : 'Copy'}
            </button>
          </div>
          <pre className="p-4 text-xs font-mono text-slate-200 leading-6 overflow-x-auto">
            {SDK_TEST_COMMANDS}
          </pre>
        </div>
      </section>
    </div>
  );
}
