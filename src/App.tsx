/**
 * @license
 * SPDX-License-Identifier: Apache-2.0
 */

import { useCallback, useEffect, useState } from 'react';
import { Download } from 'lucide-react';
import { OverviewTab } from './components/OverviewTab';
import { MemoryMapTab } from './components/MemoryMapTab';
import { SdkTab } from './components/SdkTab';
import { ExplorerTab } from './components/ExplorerTab';
import { ContractsTab } from './components/ContractsTab';
import { VerificationTab } from './components/VerificationTab';
import type {
  RepoFileResponse,
  RepoId,
  RepoTreeResponse,
  VerifyResponse,
  WorkspaceTab,
} from './types';

const NAV_ITEMS: { id: WorkspaceTab; label: string }[] = [
  { id: 'memory-map', label: 'Memory Map' },
  { id: 'overview', label: 'Overview' },
  { id: 'sdk', label: 'Dev SDK' },
  { id: 'explorer', label: 'Explorer' },
  { id: 'contracts', label: 'Contracts' },
  { id: 'verification', label: 'Verification' },
];

const DEFAULT_FILE: Record<RepoId, string> = {
  universal: 'contracts/ipc-protocol/src/lib.rs',
  sdk: 'sdk/abanto-core-sdk/src/lib.rs',
};

export default function App() {
  const [activeTab, setActiveTab] = useState<WorkspaceTab>('memory-map');
  const [activeRepo, setActiveRepo] = useState<RepoId>('sdk');
  const [trees, setTrees] = useState<Record<RepoId, RepoTreeResponse | null>>({
    universal: null,
    sdk: null,
  });
  const [selectedPath, setSelectedPath] = useState(DEFAULT_FILE.sdk);
  const [fileData, setFileData] = useState<RepoFileResponse | null>(null);
  const [loadingFile, setLoadingFile] = useState(false);
  const [verifications, setVerifications] = useState<Record<RepoId, VerifyResponse | null>>({
    universal: null,
    sdk: null,
  });
  const [verifying, setVerifying] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const loadFile = useCallback(async (repo: RepoId, filePath: string) => {
    setActiveRepo(repo);
    setSelectedPath(filePath);
    setLoadingFile(true);
    setErrorMsg(null);
    try {
      const res = await fetch(
        `/api/repo/file?repo=${encodeURIComponent(repo)}&path=${encodeURIComponent(filePath)}`,
      );
      if (!res.ok) throw new Error(`Failed to read ${filePath}`);
      const json: RepoFileResponse = await res.json();
      setFileData(json);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Unable to load file');
    } finally {
      setLoadingFile(false);
    }
  }, []);

  const runVerify = useCallback(async (target?: RepoId) => {
    setVerifying(true);
    setErrorMsg(null);
    const list: RepoId[] = target ? [target] : ['universal', 'sdk'];
    try {
      const results = await Promise.all(
        list.map(async (id) => {
          const res = await fetch(`/api/repo/verify?repo=${id}`);
          if (!res.ok) throw new Error(`Verification failed for ${id}`);
          return [id, (await res.json()) as VerifyResponse] as const;
        }),
      );
      setVerifications((prev) => {
        const next = { ...prev };
        for (const [id, data] of results) next[id] = data;
        return next;
      });
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : 'Unable to run verification');
    } finally {
      setVerifying(false);
    }
  }, []);

  useEffect(() => {
    const init = async () => {
      try {
        const [uRes, sRes] = await Promise.all([
          fetch('/api/repo/tree?repo=universal'),
          fetch('/api/repo/tree?repo=sdk'),
        ]);
        if (!uRes.ok || !sRes.ok) throw new Error('Failed to load repository trees');
        const [universal, sdk] = (await Promise.all([uRes.json(), sRes.json()])) as [
          RepoTreeResponse,
          RepoTreeResponse,
        ];
        setTrees({ universal, sdk });
      } catch (err) {
        setErrorMsg(err instanceof Error ? err.message : 'Unable to load repository metadata');
      }
    };
    init();
    loadFile('sdk', DEFAULT_FILE.sdk);
    runVerify();
  }, [loadFile, runVerify]);

  const openFileInExplorer = useCallback(
    (repo: RepoId, path: string) => {
      setActiveTab('explorer');
      loadFile(repo, path);
    },
    [loadFile],
  );

  const handleChangeRepo = useCallback(
    (repo: RepoId) => {
      loadFile(repo, DEFAULT_FILE[repo]);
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
              href="/api/repo/download-bundle"
              download="abanto-v9-and-dev-sdk-v1.0.tar.gz"
              className="inline-flex items-center gap-2 px-4 py-2 text-xs font-medium bg-slate-900 text-white rounded-md hover:bg-slate-800 transition-colors whitespace-nowrap shrink-0"
            >
              <Download className="w-3.5 h-3.5" />
              Download Bundle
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

        {activeTab === 'memory-map' && (
          <MemoryMapTab
            verification={verifications.universal}
            onOpenFile={(p) => openFileInExplorer('universal', p)}
          />
        )}

        {activeTab === 'overview' && (
          <OverviewTab
            tree={trees.universal}
            onOpenExplorer={(p) => openFileInExplorer('universal', p)}
            onOpenVerification={() => setActiveTab('verification')}
          />
        )}

        {activeTab === 'sdk' && (
          <SdkTab
            sdkTree={trees.sdk}
            sdkVerification={verifications.sdk}
            onOpenFile={openFileInExplorer}
          />
        )}

        {activeTab === 'explorer' && (
          <ExplorerTab
            activeRepo={activeRepo}
            onChangeRepo={handleChangeRepo}
            tree={trees[activeRepo]}
            selectedPath={selectedPath}
            fileData={fileData}
            loadingFile={loadingFile}
            onSelectFile={(p) => loadFile(activeRepo, p)}
          />
        )}

        {activeTab === 'contracts' && (
          <ContractsTab onOpenFile={(p) => openFileInExplorer('universal', p)} />
        )}

        {activeTab === 'verification' && (
          <VerificationTab
            universalVerification={verifications.universal}
            sdkVerification={verifications.sdk}
            verifying={verifying}
            onRunVerify={runVerify}
          />
        )}
      </main>

      <footer className="border-t border-slate-200 bg-white">
        <div className="max-w-7xl mx-auto px-4 sm:px-6 py-4 flex flex-col sm:flex-row sm:items-center justify-between gap-2 text-xs text-slate-500">
          <span>ABANTO Universal Kernel v9.0 & Developer SDK v1.0</span>
          <span>Apache-2.0 OR MIT · Rust #![no_std] bare-metal workspaces</span>
        </div>
      </footer>
    </div>
  );
}
