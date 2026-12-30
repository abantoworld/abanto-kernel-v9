import { useState } from 'react';
import { Check, Copy, RefreshCw } from 'lucide-react';
import { REAL_PC_COMMANDS } from '../data/architecture';
import type { RepoId, VerifyResponse } from '../types';

interface VerificationTabProps {
  universalVerification: VerifyResponse | null;
  sdkVerification: VerifyResponse | null;
  verifying: boolean;
  onRunVerify: (repo?: RepoId) => void;
}

export function VerificationTab({
  universalVerification,
  sdkVerification,
  verifying,
  onRunVerify,
}: VerificationTabProps) {
  const [copiedCmd, setCopiedCmd] = useState(false);

  const handleCopyCommands = async () => {
    await navigator.clipboard.writeText(REAL_PC_COMMANDS);
    setCopiedCmd(true);
    window.setTimeout(() => setCopiedCmd(false), 1600);
  };

  const statusTone = (status: 'pass' | 'fail' | 'not_run') => {
    if (status === 'pass') return 'text-emerald-700';
    if (status === 'fail') return 'text-red-700';
    return 'text-amber-700';
  };

  const statusText = (status: 'pass' | 'fail' | 'not_run') => {
    if (status === 'pass') return 'PASS';
    if (status === 'fail') return 'FAIL';
    return 'NOT RUN';
  };

  const renderAuditTable = (title: string, scriptLabel: string, data: VerifyResponse | null) => (
    <section className="space-y-3">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h3 className="text-base font-semibold text-slate-900">{title}</h3>
        <span className="font-mono text-xs text-slate-500">{scriptLabel}</span>
      </div>
      <div className="bg-white border border-slate-200 rounded-lg overflow-x-auto">
        <table className="w-full text-left border-collapse text-sm">
          <thead>
            <tr className="border-b border-slate-200 bg-slate-50 text-xs font-medium text-slate-600">
              <th className="py-3 px-4 w-28 whitespace-nowrap">Result</th>
              <th className="py-3 px-4 whitespace-nowrap">Verification Check</th>
              <th className="py-3 px-4">Observed Output</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-100">
            {!data ? (
              <tr>
                <td colSpan={3} className="py-6 px-4 text-xs text-slate-500 text-center">
                  Loading live verification output...
                </td>
              </tr>
            ) : (
              data.checks.map((check) => (
                <tr key={check.id} className="hover:bg-slate-50">
                  <td className={`py-3 px-4 font-mono text-xs font-semibold whitespace-nowrap ${statusTone(check.status)}`}>
                    {statusText(check.status)}
                  </td>
                  <td className="py-3 px-4 text-xs font-medium text-slate-900 whitespace-nowrap">
                    {check.title}
                  </td>
                  <td className="py-3 px-4 text-xs text-slate-600">{check.detail}</td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>
    </section>
  );

  return (
    <div className="space-y-8">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div className="max-w-2xl">
          <h2 className="text-xl font-semibold text-slate-900">
            Static Audits & Host Toolchain Detection
          </h2>
          <p className="mt-1 text-sm text-slate-600">
            Runs both repository auditors live on disk. Rust compilation and QEMU boot tests are
            reported honestly as <code className="font-mono text-xs bg-slate-200/70 px-1 py-0.5 rounded">NOT RUN</code> when
            the toolchain is absent.
          </p>
        </div>

        <button
          type="button"
          onClick={() => onRunVerify()}
          disabled={verifying}
          className="inline-flex items-center gap-2 px-4 py-2 text-sm font-medium bg-slate-900 text-white rounded-md hover:bg-slate-800 disabled:opacity-60 transition-colors whitespace-nowrap shrink-0 self-start sm:self-center"
        >
          <RefreshCw className={`w-4 h-4 ${verifying ? 'animate-spin' : ''}`} />
          {verifying ? 'Running Audits...' : 'Re-run All Audits'}
        </button>
      </div>

      {renderAuditTable('ABANTO-DEV-SDK v1.0', 'ABANTO-DEV-SDK/tools/verify-sdk.py', sdkVerification)}
      {renderAuditTable('ABANTO-UNIVERSAL v9.0 (Phase 1)', 'ABANTO-UNIVERSAL/tools/build/verify-phase1.py', universalVerification)}

      <section className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
        <div className="lg:col-span-5 bg-white border border-slate-200 rounded-lg overflow-hidden">
          <div className="px-4 py-3 border-b border-slate-200 bg-slate-50 text-xs font-medium text-slate-700">
            Detected Container Toolchain
          </div>
          <dl className="divide-y divide-slate-100 text-xs">
            {(sdkVerification || universalVerification) &&
              Object.entries((sdkVerification || universalVerification)!.toolchain).map(
                ([tool, resolvedPath]) => (
                  <div key={tool} className="px-4 py-2.5 flex items-center justify-between gap-4">
                    <dt className="font-mono font-medium text-slate-800">{tool}</dt>
                    <dd
                      className={`font-mono truncate ${
                        resolvedPath ? 'text-emerald-700' : 'text-amber-700'
                      }`}
                    >
                      {resolvedPath || 'Not Installed'}
                    </dd>
                  </div>
                ),
              )}
          </dl>
        </div>

        <div className="lg:col-span-7 bg-slate-950 border border-slate-800 rounded-lg overflow-hidden">
          <div className="px-4 py-3 border-b border-slate-800 flex items-center justify-between gap-4">
            <span className="text-xs font-medium text-slate-300">
              Compile & Test on Your Real PC (Linux / WSL2 / macOS)
            </span>
            <button
              type="button"
              onClick={handleCopyCommands}
              className="inline-flex items-center gap-1.5 px-2.5 py-1 text-xs font-medium text-slate-200 bg-slate-800 hover:bg-slate-700 rounded transition-colors whitespace-nowrap shrink-0"
            >
              {copiedCmd ? <Check className="w-3.5 h-3.5 text-emerald-400" /> : <Copy className="w-3.5 h-3.5" />}
              {copiedCmd ? 'Copied' : 'Copy Commands'}
            </button>
          </div>
          <pre className="p-4 text-xs font-mono text-slate-200 leading-6 overflow-x-auto">
            {REAL_PC_COMMANDS}
          </pre>
        </div>
      </section>
    </div>
  );
}
