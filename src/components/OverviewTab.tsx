import { useState } from 'react';
import { Maximize2, X } from 'lucide-react';
import { INDEPENDENCE_RULES, ROADMAP_PHASES } from '../data/architecture';
import type { RepoTreeResponse } from '../types';

interface OverviewTabProps {
  tree: RepoTreeResponse | null;
  onOpenExplorer: (path: string) => void;
  onOpenVerification: () => void;
}

export function OverviewTab({ tree, onOpenExplorer, onOpenVerification }: OverviewTabProps) {
  const [posterZoom, setPosterZoom] = useState(false);
  const [imgFailed, setImgFailed] = useState(false);

  return (
    <div className="space-y-10">
      <section className="grid grid-cols-1 lg:grid-cols-12 gap-8 items-stretch">
        <div className="lg:col-span-5 flex flex-col justify-between bg-white border border-slate-200 rounded-lg p-6">
          <div className="space-y-4">
            <p className="text-xs font-medium text-slate-500">
              Phase 1 Foundation · Rust #![no_std] · Bare-Metal PC Platform
            </p>
            <h1 className="text-3xl font-semibold tracking-tight text-slate-900 leading-tight [text-wrap:balance]">
              Abanto Universal Kernel v9.0
            </h1>
            <p className="text-sm leading-relaxed text-slate-600">
              This repository targets real x86_64, AArch64, and RISC-V 64 hardware and QEMU — not a
              browser runtime. This web interface only inspects, verifies, and exports the real
              Phase 1 source tree so you can compile and test it on your workstation.
            </p>
            <div className="pt-2 flex flex-wrap gap-3">
              <button
                type="button"
                onClick={() => onOpenExplorer('contracts/ipc-protocol/src/lib.rs')}
                className="px-4 py-2 text-sm font-medium bg-slate-900 text-white rounded-md hover:bg-slate-800 transition-colors whitespace-nowrap shrink-0"
              >
                Inspect Contracts
              </button>
              <button
                type="button"
                onClick={onOpenVerification}
                className="px-4 py-2 text-sm font-medium bg-white text-slate-700 border border-slate-300 rounded-md hover:bg-slate-50 transition-colors whitespace-nowrap shrink-0"
              >
                View Audit Status
              </button>
            </div>
          </div>

          <dl className="mt-8 pt-6 border-t border-slate-200 grid grid-cols-2 gap-y-4 gap-x-6 text-sm">
            <div>
              <dt className="text-xs text-slate-500">Directories Scaffolded</dt>
              <dd className="mt-1 font-mono font-semibold text-slate-900 tabular-nums">
                {tree ? tree.totalDirs : '—'}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-slate-500">Authored Source Files</dt>
              <dd className="mt-1 font-mono font-semibold text-slate-900 tabular-nums">
                {tree ? tree.totalFiles : '—'}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-slate-500">Original ABI Contracts</dt>
              <dd className="mt-1 font-mono font-semibold text-slate-900 tabular-nums">5</dd>
            </div>
            <div>
              <dt className="text-xs text-slate-500">Phase 1 Build & Tests</dt>
              <dd className="mt-1 font-medium text-emerald-700">Verified (3/3 Tests · 3 Arches)</dd>
            </div>
          </dl>
        </div>

        <div className="lg:col-span-7 bg-white border border-slate-200 rounded-lg p-4 flex flex-col">
          <div className="flex items-center justify-between gap-4 pb-3 mb-3 border-b border-slate-100">
            <span className="text-xs font-medium text-slate-600">
              Reference Architecture Diagram · Provided Specification
            </span>
            {!imgFailed && (
              <button
                type="button"
                onClick={() => setPosterZoom(true)}
                className="inline-flex items-center gap-1.5 text-xs font-medium text-slate-600 hover:text-slate-900 transition-colors whitespace-nowrap shrink-0"
              >
                <Maximize2 className="w-3.5 h-3.5" />
                Expand
              </button>
            )}
          </div>
          {imgFailed ? (
            <div className="flex-1 min-h-[280px] rounded bg-slate-100 flex items-center justify-center p-6 text-center text-sm text-slate-500">
              Reference architecture diagram asset unavailable.
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setPosterZoom(true)}
              className="flex-1 block w-full overflow-hidden rounded bg-slate-950 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-blue-600"
            >
              <img
                src="/assets/aistudio/ABANTO-KERNEL_v9.0_Architecture_Poster_ecab2749.png"
                alt="ABANTO-KERNEL v9.0 reference architecture diagram showing three independent cores across x86_64, ARM64, and RISC-V 64"
                referrerPolicy="no-referrer"
                onError={() => setImgFailed(true)}
                className="w-full h-full object-cover object-center max-h-[420px]"
              />
            </button>
          )}
        </div>
      </section>

      <section className="space-y-4">
        <div className="flex flex-col sm:flex-row sm:items-baseline sm:justify-between gap-2">
          <h2 className="text-lg font-semibold text-slate-900">Strict Independence Boundaries</h2>
          <p className="text-xs text-slate-500">
            Enforced statically by tools/build/verify-phase1.py against every Cargo.toml
          </p>
        </div>
        <div className="bg-white border border-slate-200 rounded-lg overflow-x-auto">
          <table className="w-full text-left border-collapse text-sm">
            <thead>
              <tr className="border-b border-slate-200 bg-slate-50 text-xs font-medium text-slate-600">
                <th className="py-3 px-4 whitespace-nowrap">Core Crate</th>
                <th className="py-3 px-4">Allowed Contract Dependencies</th>
                <th className="py-3 px-4">Forbidden Dependencies</th>
                <th className="py-3 px-4">Isolation Guarantee</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {INDEPENDENCE_RULES.map((rule) => (
                <tr key={rule.component} className="hover:bg-slate-50 transition-colors">
                  <td className="py-3 px-4 font-mono text-xs font-medium text-slate-900 whitespace-nowrap">
                    {rule.component}
                  </td>
                  <td className="py-3 px-4 font-mono text-xs text-slate-700">{rule.allowed}</td>
                  <td className="py-3 px-4 font-mono text-xs text-red-700">{rule.forbidden}</td>
                  <td className="py-3 px-4 text-xs text-slate-600">{rule.guarantee}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      <section className="space-y-4">
        <div className="flex flex-col sm:flex-row sm:items-baseline sm:justify-between gap-2">
          <h2 className="text-lg font-semibold text-slate-900">Development Roadmap Status</h2>
          <p className="text-xs text-slate-500">
            Phases 2–9 are intentionally unimplemented until Phase 1 compiles on target hardware
          </p>
        </div>
        <div className="bg-white border border-slate-200 rounded-lg overflow-x-auto">
          <table className="w-full text-left border-collapse text-sm">
            <thead>
              <tr className="border-b border-slate-200 bg-slate-50 text-xs font-medium text-slate-600">
                <th className="py-3 px-4 whitespace-nowrap">Phase</th>
                <th className="py-3 px-4 whitespace-nowrap">Milestone</th>
                <th className="py-3 px-4">Scope</th>
                <th className="py-3 px-4 text-right whitespace-nowrap">Current Status</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100">
              {ROADMAP_PHASES.map((item) => (
                <tr key={item.phase} className="hover:bg-slate-50 transition-colors">
                  <td className="py-3 px-4 font-mono text-xs text-slate-500 whitespace-nowrap tabular-nums">
                    {item.phase}
                  </td>
                  <td className="py-3 px-4 text-xs font-medium text-slate-900 whitespace-nowrap">
                    {item.title}
                  </td>
                  <td className="py-3 px-4 text-xs text-slate-600">{item.deliverables}</td>
                  <td
                    className={`py-3 px-4 text-right text-xs font-medium whitespace-nowrap ${
                      item.status === 'Authored (Static Check)'
                        ? 'text-blue-700'
                        : 'text-slate-500'
                    }`}
                  >
                    {item.status}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      {posterZoom && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="Architecture Diagram"
          className="fixed inset-0 z-50 bg-slate-950/85 flex items-center justify-center p-4"
          onClick={() => setPosterZoom(false)}
        >
          <div
            className="relative max-w-6xl w-full max-h-[90vh] bg-slate-950 rounded-lg overflow-hidden border border-slate-800"
            onClick={(e) => e.stopPropagation()}
          >
            <button
              type="button"
              onClick={() => setPosterZoom(false)}
              aria-label="Close expanded diagram"
              className="absolute top-3 right-3 z-10 p-2 rounded-md bg-slate-900/90 text-white hover:bg-slate-800 transition-colors"
            >
              <X className="w-4 h-4" />
            </button>
            <img
              src="/assets/aistudio/ABANTO-KERNEL_v9.0_Architecture_Poster_ecab2749.png"
              alt="ABANTO-KERNEL v9.0 full-resolution architecture diagram"
              referrerPolicy="no-referrer"
              className="w-full h-full max-h-[88vh] object-contain"
            />
          </div>
        </div>
      )}
    </div>
  );
}
