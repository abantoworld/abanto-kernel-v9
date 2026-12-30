/**
 * @license
 * SPDX-License-Identifier: Apache-2.0
 */

import { useCallback, useEffect, useState } from 'react';
import { Download } from 'lucide-react';
import { OverviewTab } from './components/OverviewTab';
import { ExplorerTab } from './components/ExplorerTab';
import { ContractsTab } from './components/ContractsTab';
import { VerificationTab } from './components/VerificationTab';
import type { RepoFileResponse, RepoTreeResponse, VerifyResponse, WorkspaceTab } from './types';

const NAV_ITEMS: { id: WorkspaceTab; label: string }[] = [
  { id: 'overview', label: 'Overview' },
  { id: 'explorer', label: 'Explorer' },
  { id: 'contracts', label: 'Contracts' },
  { id: 'verification', label: 'Verification' },
];

export default function App() {
  const [activeTab, setActiveTab] = useState<WorkspaceTab>('overview');
  const [tree, setTree] = useState<RepoTreeResponse | null>(null);
  const [selectedPath, setSelectedPath] = useState('contracts/ipc-protocol/src/lib.rs');
  const [fileData, setFileData] = useState<RepoFileResponse | null>(null);
  const [loadingFile, setLoadingFile] = useState(false);
  const [verification, setVerification] = useState<VerifyResponse | null>(null);
  const [verifying, setVerifying] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const loadFile = useCallback(async (filePath: string) => {
    setSelectedPath(filePath);
    setLoadingFile(true);
    setErrorMsg(null);
    try {
      const res = await fetch(`/api/repo/file?path=${encodeURIComponent(filePath)}`);
      if (!res.ok) throw new Error(`Failed to read ${filePath}`);
      const json: RepoFileResponse = await res.json();
      setFileData(json);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Unable to load file');
    } finally {
      setLoadingFile(false);
    }
  }, []);

  const runVerify = useCallback(async () => {
    setVerifying(true);
    setErrorMsg(null);
    try {
      const res = await fetch('/api/repo/verify');
      if (!res.ok) throw new Error('Verification endpoint failed');
      const json: VerifyResponse = await res.json();
      setVerification(json);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Unable to run verification');
    } finally {
      setVerifying(false);
    }
  }, []);

  useEffect(() => {
    const init = async () => {
      try {
        const res = await fetch('/api/repo/tree');
        if (!res.ok) throw new Error('Failed to load repository tree');
        const data: RepoTreeResponse = await res.json();
        setTree(data);
      } catch (err) {
        setErrorMsg(err instanceof Error ? err.message : 'Unable to load repository metadata');
      }
    };
    init();
    loadFile('contracts/ipc-protocol/src/lib.rs');
    runVerify();
  }, [loadFile, runVerify]);

  const openFileInExplorer = useCallback(
    (path: string) => {
      setActiveTab('explorer');
      loadFile(path);
    },
    [loadFile],
  );

  return (
    <div className="min-h-screen flex flex-col bg-slate-50 text-slate-900">
      <header className="sticky top-0 z-30 bg-white/95 backdrop-blur border-b border-slate-200">
        <div className="max-w-7xl mx-auto px-4 sm:px-6 h-16 flex items-center justify-between gap-8">
          <a
            href="#overview"
            onClick={(e) => {
              e.preventDefault();
              setActiveTab('overview');
            }}
            className="text-base font-semibold tracking-tight text-slate-900 whitespace-nowrap shrink-0"
          >
            ABANTO Universal
          </a>

          <nav className="hidden md:flex items-center gap-6" aria-label="Workspace sections">
            {NAV_ITEMS.map((item) => {
              const active = activeTab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setActiveTab(item.id)}
                  className={`py-1 text-sm font-medium border-b-2 transition-colors whitespace-nowrap shrink-0 ${
                    active
                      ? 'border-blue-700 text-slate-900'
                      : 'border-transparent text-slate-600 hover:text-slate-900'
                  }`}
                >
                  {item.label}
                </button>
              );
            })}
          </nav>

          <div className="flex items-center shrink-0">
            <a
              href="/api/repo/download"
              download="abanto-universal-v9-phase1.tar.gz"
              className="inline-flex items-center gap-2 px-4 py-2 text-xs font-medium bg-slate-900 text-white rounded-md hover:bg-slate-800 transition-colors whitespace-nowrap shrink-0"
            >
              <Download className="w-3.5 h-3.5" />
              Download Archive
            </a>
          </div>
        </div>

        <nav
          className="md:hidden border-t border-slate-100 px-4 flex items-center gap-5 overflow-x-auto h-11"
          aria-label="Mobile workspace sections"
        >
          {NAV_ITEMS.map((item) => {
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setActiveTab(item.id)}
                className={`h-full text-xs font-medium border-b-2 transition-colors whitespace-nowrap shrink-0 ${
                  active ? 'border-blue-700 text-slate-900' : 'border-transparent text-slate-600'
                }`}
              >
                {item.label}
              </button>
            );
          })}
        </nav>
      </header>

      <main className="flex-1 max-w-7xl w-full mx-auto px-4 sm:px-6 py-8">
        {errorMsg && (
          <div className="mb-6 px-4 py-3 bg-red-50 border border-red-200 rounded-md text-xs text-red-800">
            {errorMsg}
          </div>
        )}

        {activeTab === 'overview' && (
          <OverviewTab
            tree={tree}
            onOpenExplorer={openFileInExplorer}
            onOpenVerification={() => setActiveTab('verification')}
          />
        )}

        {activeTab === 'explorer' && (
          <ExplorerTab
            tree={tree}
            selectedPath={selectedPath}
            fileData={fileData}
            loadingFile={loadingFile}
            onSelectFile={loadFile}
          />
        )}

        {activeTab === 'contracts' && <ContractsTab onOpenFile={openFileInExplorer} />}

        {activeTab === 'verification' && (
          <VerificationTab
            verification={verification}
            verifying={verifying}
            onRunVerify={runVerify}
          />
        )}
      </main>

      <footer className="border-t border-slate-200 bg-white">
        <div className="max-w-7xl mx-auto px-4 sm:px-6 py-4 flex flex-col sm:flex-row sm:items-center justify-between gap-2 text-xs text-slate-500">
          <span>ABANTO Universal Kernel v9.0 · Phase 1 Repository Workbench</span>
          <span>Apache-2.0 OR MIT · Rust #![no_std] bare-metal source tree</span>
        </div>
      </footer>
    </div>
  );
}
