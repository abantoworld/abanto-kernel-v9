import { useMemo, useState } from 'react';
import { Check, Copy, Download, FileCode, Folder, Search } from 'lucide-react';
import type { RepoFileResponse, RepoId, RepoTreeResponse } from '../types';

interface ExplorerTabProps {
  activeRepo: RepoId;
  onChangeRepo: (repo: RepoId) => void;
  tree: RepoTreeResponse | null;
  selectedPath: string;
  fileData: RepoFileResponse | null;
  loadingFile: boolean;
  onSelectFile: (path: string) => void;
}

const STATUS_LABEL: Record<string, string> = {
  authored: 'Contract / Source',
  skeleton: 'Skeleton (Not Implemented)',
  config: 'Config / Script',
  doc: 'Documentation',
};

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

export function ExplorerTab({
  activeRepo,
  onChangeRepo,
  tree,
  selectedPath,
  fileData,
  loadingFile,
  onSelectFile,
}: ExplorerTabProps) {
  const [query, setQuery] = useState('');
  const [filterKind, setFilterKind] = useState<'all' | 'authored' | 'skeleton' | 'config' | 'doc'>('all');
  const [copied, setCopied] = useState(false);

  const visibleFiles = useMemo(() => {
    if (!tree) return [];
    const q = query.trim().toLowerCase();
    return tree.entries.filter((entry) => {
      if (entry.kind !== 'file') return false;
      if (filterKind !== 'all' && entry.phaseStatus !== filterKind) return false;
      if (!q) return true;
      return entry.path.toLowerCase().includes(q);
    });
  }, [tree, query, filterKind]);

  const handleCopy = async () => {
    if (!fileData) return;
    await navigator.clipboard.writeText(fileData.content);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1600);
  };

  const handleDownloadSingle = () => {
    if (!fileData) return;
    const blob = new Blob([fileData.content], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = fileData.path.split('/').pop() || 'file.txt';
    a.click();
    URL.revokeObjectURL(url);
  };

  const lines = useMemo(() => (fileData ? fileData.content.split('\n') : []), [fileData]);

  return (
    <div className="space-y-4">
      <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-4">
        <div className="flex flex-wrap items-center gap-3">
          <div className="inline-flex items-center gap-1 p-1 bg-slate-200/70 rounded-md">
            {(
              [
                ['universal', 'ABANTO-UNIVERSAL'],
                ['sdk', 'ABANTO-DEV-SDK'],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                onClick={() => onChangeRepo(id)}
                className={`px-3 py-1.5 text-xs font-mono font-medium rounded transition-colors whitespace-nowrap shrink-0 ${
                  activeRepo === id
                    ? 'bg-slate-900 text-white'
                    : 'text-slate-700 hover:text-slate-900'
                }`}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="relative w-64 sm:w-72">
            <Search className="w-4 h-4 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter repository files..."
              aria-label="Filter repository files"
              className="w-full pl-9 pr-3 py-1.5 text-sm bg-white border border-slate-300 rounded-md focus:outline-none focus:ring-2 focus:ring-blue-600/20 focus:border-blue-600"
            />
          </div>
        </div>

        <div className="flex items-center gap-1 p-1 bg-slate-200/70 rounded-md overflow-x-auto">
          {(
            [
              ['all', 'All Files'],
              ['authored', 'Source'],
              ['skeleton', 'Skeletons'],
              ['config', 'Configs'],
              ['doc', 'Docs'],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setFilterKind(id)}
              className={`px-3 py-1.5 text-xs font-medium rounded transition-colors whitespace-nowrap shrink-0 ${
                filterKind === id
                  ? 'bg-white text-slate-900 shadow-sm'
                  : 'text-slate-600 hover:text-slate-900'
              }`}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-12 bg-white border border-slate-200 rounded-lg overflow-hidden min-h-[600px]">
        <aside className="lg:col-span-4 border-b lg:border-b-0 lg:border-r border-slate-200 flex flex-col max-h-[680px]">
          <div className="px-4 py-3 border-b border-slate-200 bg-slate-50 flex items-center justify-between text-xs text-slate-600">
            <span className="font-mono font-medium inline-flex items-center gap-1.5">
              <Folder className="w-3.5 h-3.5 text-slate-500" />
              {activeRepo === 'sdk' ? 'ABANTO-DEV-SDK' : 'ABANTO-UNIVERSAL'}
            </span>
            <span className="font-mono tabular-nums">{visibleFiles.length} files</span>
          </div>

          <div className="overflow-y-auto divide-y divide-slate-100 flex-1">
            {visibleFiles.length === 0 ? (
              <div className="p-6 text-xs text-slate-500 text-center">
                No files match the current filter.
              </div>
            ) : (
              visibleFiles.map((file) => {
                const isSelected = file.path === selectedPath;
                return (
                  <button
                    key={file.path}
                    type="button"
                    onClick={() => onSelectFile(file.path)}
                    className={`w-full text-left px-4 py-2.5 flex items-start justify-between gap-3 transition-colors ${
                      isSelected ? 'bg-blue-50 text-blue-900' : 'hover:bg-slate-50 text-slate-700'
                    }`}
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <FileCode className={`w-3.5 h-3.5 shrink-0 ${isSelected ? 'text-blue-600' : 'text-slate-400'}`} />
                        <span className="font-mono text-xs font-medium truncate">{file.path}</span>
                      </div>
                      <p className="mt-0.5 pl-5 text-[11px] text-slate-500">
                        {STATUS_LABEL[file.phaseStatus || 'authored']} · {file.sha256}
                      </p>
                    </div>
                    <span className="font-mono text-[11px] text-slate-400 shrink-0 tabular-nums">
                      {formatBytes(file.size)}
                    </span>
                  </button>
                );
              })
            )}
          </div>
        </aside>

        <div className="lg:col-span-8 flex flex-col max-h-[680px]">
          <div className="px-4 py-3 border-b border-slate-200 bg-slate-50 flex flex-wrap items-center justify-between gap-3">
            <div className="min-w-0">
              <p className="font-mono text-xs font-medium text-slate-900 truncate">
                {selectedPath || 'Select a file'}
              </p>
              {fileData && (
                <p className="text-[11px] text-slate-500 font-mono tabular-nums mt-0.5">
                  {formatBytes(fileData.size)} · {lines.length} lines · sha256:{fileData.sha256.slice(0, 16)}
                </p>
              )}
            </div>

            {fileData && (
              <div className="flex items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={handleCopy}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium bg-white text-slate-700 border border-slate-300 rounded-md hover:bg-slate-50 transition-colors whitespace-nowrap shrink-0"
                >
                  {copied ? <Check className="w-3.5 h-3.5 text-emerald-600" /> : <Copy className="w-3.5 h-3.5" />}
                  {copied ? 'Copied' : 'Copy'}
                </button>
                <button
                  type="button"
                  onClick={handleDownloadSingle}
                  className="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium bg-white text-slate-700 border border-slate-300 rounded-md hover:bg-slate-50 transition-colors whitespace-nowrap shrink-0"
                >
                  <Download className="w-3.5 h-3.5" />
                  Save File
                </button>
              </div>
            )}
          </div>

          <div className="flex-1 overflow-auto bg-slate-950 text-slate-100">
            {loadingFile ? (
              <div className="p-6 text-xs font-mono text-slate-400">Loading file from disk...</div>
            ) : !fileData ? (
              <div className="p-6 text-xs font-mono text-slate-400">
                Choose any file from the left tree to inspect its live source on disk.
              </div>
            ) : (
              <table className="w-full text-xs font-mono leading-6 border-collapse">
                <tbody>
                  {lines.map((line, index) => (
                    <tr key={index} className="hover:bg-slate-900/70">
                      <td className="select-none text-right pr-4 pl-4 text-slate-500 w-12 align-top tabular-nums">
                        {index + 1}
                      </td>
                      <td className="pr-6 whitespace-pre text-slate-200">{line || ' '}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
