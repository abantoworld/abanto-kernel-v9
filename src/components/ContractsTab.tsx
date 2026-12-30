import { ArrowUpRight } from 'lucide-react';
import { CONTRACT_SPECS } from '../data/architecture';

interface ContractsTabProps {
  onOpenFile: (path: string) => void;
}

export function ContractsTab({ onOpenFile }: ContractsTabProps) {
  return (
    <div className="space-y-8">
      <div className="max-w-2xl">
        <h2 className="text-xl font-semibold text-slate-900">
          Original Versioned API and ABI Contracts
        </h2>
        <p className="mt-2 text-sm text-slate-600 leading-relaxed">
          Every independent subsystem communicates exclusively across these five{' '}
          <code className="text-xs bg-slate-200/70 px-1 py-0.5 rounded">#![no_std]</code> Rust
          contracts. Breaking changes require incrementing the contract major version constant.
        </p>
      </div>

      <div className="space-y-6">
        {CONTRACT_SPECS.map((spec) => (
          <article
            key={spec.crateName}
            className="bg-white border border-slate-200 rounded-lg overflow-hidden"
          >
            <div className="px-6 py-4 border-b border-slate-200 flex flex-col sm:flex-row sm:items-center justify-between gap-4">
              <div>
                <div className="flex flex-wrap items-baseline gap-2">
                  <h3 className="font-mono text-base font-semibold text-slate-900">
                    {spec.crateName}
                  </h3>
                  <span className="text-xs text-slate-500 font-mono">
                    v{spec.version} · {spec.path}
                  </span>
                </div>
                <p className="mt-1 text-sm text-slate-600">{spec.summary}</p>
              </div>
              <button
                type="button"
                onClick={() => onOpenFile(spec.path)}
                className="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium bg-slate-900 text-white rounded-md hover:bg-slate-800 transition-colors whitespace-nowrap shrink-0 self-start sm:self-center"
              >
                Open Source
                <ArrowUpRight className="w-3.5 h-3.5" />
              </button>
            </div>

            <div className="px-6 py-3 bg-slate-50 border-b border-slate-100 flex flex-wrap gap-x-8 gap-y-1 text-xs text-slate-600">
              <span>
                <strong className="font-medium text-slate-800">Allowed Deps:</strong>{' '}
                <code className="font-mono">{spec.dependencies}</code>
              </span>
              <span>
                <strong className="font-medium text-slate-800">Forbidden:</strong>{' '}
                <code className="font-mono text-red-700">{spec.forbidden}</code>
              </span>
            </div>

            <div className="overflow-x-auto">
              <table className="w-full text-left border-collapse text-xs">
                <thead>
                  <tr className="border-b border-slate-100 text-slate-500 font-medium">
                    <th className="py-2.5 px-6 whitespace-nowrap">#[repr(C)] Type</th>
                    <th className="py-2.5 px-4 text-right whitespace-nowrap">Size</th>
                    <th className="py-2.5 px-4 text-right whitespace-nowrap">Align</th>
                    <th className="py-2.5 px-6">Contract Purpose</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-100">
                  {spec.layouts.map((layout) => (
                    <tr key={layout.typeName} className="hover:bg-slate-50">
                      <td className="py-2.5 px-6 font-mono font-medium text-slate-900 whitespace-nowrap">
                        {layout.typeName}
                      </td>
                      <td className="py-2.5 px-4 font-mono text-right text-slate-700 tabular-nums whitespace-nowrap">
                        {layout.size}
                      </td>
                      <td className="py-2.5 px-4 font-mono text-right text-slate-700 tabular-nums whitespace-nowrap">
                        {layout.alignment}
                      </td>
                      <td className="py-2.5 px-6 text-slate-600">{layout.purpose}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </article>
        ))}
      </div>
    </div>
  );
}
