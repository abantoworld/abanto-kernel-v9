export type WorkspaceTab = 'overview' | 'explorer' | 'contracts' | 'verification';

export interface RepoEntry {
  path: string;
  name: string;
  kind: 'file' | 'dir';
  size: number;
  sha256?: string;
  phaseStatus?: 'authored' | 'skeleton' | 'config' | 'doc' | 'empty';
}

export interface RepoTreeResponse {
  root: string;
  totalFiles: number;
  totalDirs: number;
  totalBytes: number;
  entries: RepoEntry[];
}

export interface RepoFileResponse {
  path: string;
  size: number;
  sha256: string;
  content: string;
}

export interface VerifyCheck {
  id: string;
  title: string;
  status: 'pass' | 'fail' | 'not_run';
  detail: string;
}

export interface VerifyResponse {
  root: string;
  static_passed: boolean;
  checks: VerifyCheck[];
  toolchain: Record<string, string | null>;
}
