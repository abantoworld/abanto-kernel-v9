import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';
import express from 'express';

const execFileAsync = promisify(execFile);
const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

const REPOS = {
  universal: { name: 'ABANTO-UNIVERSAL', dir: path.resolve(__dirname, 'ABANTO-UNIVERSAL'), audit: 'tools/build/verify-phase1.py' },
  sdk: { name: 'ABANTO-DEV-SDK', dir: path.resolve(__dirname, 'ABANTO-DEV-SDK'), audit: 'tools/verify-sdk.py' },
} as const;

type RepoId = keyof typeof REPOS;
const PORT = Number(process.env.PORT) || 3000;

interface RepoEntry {
  path: string;
  name: string;
  kind: 'file' | 'dir';
  size: number;
  sha256?: string;
  phaseStatus?: 'authored' | 'skeleton' | 'config' | 'doc' | 'empty';
}

function parseRepoId(raw: unknown): RepoId {
  return raw === 'sdk' ? 'sdk' : 'universal';
}

function classifyFile(relPath: string, content: string): RepoEntry['phaseStatus'] {
  if (relPath.endsWith('.gitkeep')) return 'empty';
  if (relPath.endsWith('.md')) return 'doc';
  if (
    relPath.endsWith('Cargo.toml') ||
    relPath.endsWith('.toml') ||
    relPath.endsWith('.json') ||
    relPath.endsWith('.ld') ||
    relPath.endsWith('.sh') ||
    relPath.endsWith('.py')
  ) {
    return 'config';
  }
  if (content.includes('NOT IMPLEMENTED')) return 'skeleton';
  return 'authored';
}

function walkRepo(dir: string, relBase = ''): RepoEntry[] {
  const entries: RepoEntry[] = [];
  if (!fs.existsSync(dir)) return entries;

  const items = fs.readdirSync(dir, { withFileTypes: true }).sort((a, b) => {
    if (a.isDirectory() && !b.isDirectory()) return -1;
    if (!a.isDirectory() && b.isDirectory()) return 1;
    return a.name.localeCompare(b.name);
  });

  for (const item of items) {
    if (item.name === '__pycache__' || item.name === 'target') continue;
    const abs = path.join(dir, item.name);
    const rel = relBase ? `${relBase}/${item.name}` : item.name;
    if (item.isDirectory()) {
      entries.push({ path: rel, name: item.name, kind: 'dir', size: 0 });
      entries.push(...walkRepo(abs, rel));
    } else if (item.isFile()) {
      if (item.name === '.gitkeep') continue;
      const buf = fs.readFileSync(abs);
      const sha256 = crypto.createHash('sha256').update(buf).digest('hex').slice(0, 12);
      const text = buf.subarray(0, 2048).toString('utf8');
      entries.push({
        path: rel,
        name: item.name,
        kind: 'file',
        size: buf.byteLength,
        sha256,
        phaseStatus: classifyFile(rel, text),
      });
    }
  }
  return entries;
}

function resolveSafePath(repoDir: string, relPath: string): string | null {
  if (!relPath || relPath.includes('\0') || path.isAbsolute(relPath)) return null;
  const resolved = path.resolve(repoDir, relPath);
  if (!resolved.startsWith(repoDir + path.sep)) return null;
  return resolved;
}

function sendTarArchive(res: express.Response, filename: string, folders: string[]) {
  res.setHeader('Content-Type', 'application/gzip');
  res.setHeader('Content-Disposition', `attachment; filename="${filename}"`);
  const args = ['-czf', '-', '--exclude=__pycache__', '--exclude=target', '-C', __dirname, ...folders];
  const child = execFile('/usr/bin/tar', args, { maxBuffer: 64 * 1024 * 1024, encoding: 'buffer' }, (err, stdout) => {
    if (err) {
      if (!res.headersSent) {
        res.status(500).json({ error: 'Failed to create archive' });
      } else {
        res.end();
      }
      return;
    }
    res.end(stdout);
  });
  child.on('error', () => {
    if (!res.headersSent) res.status(500).json({ error: 'Archive command unavailable' });
  });
}

async function start() {
  const app = express();

  app.get('/api/repo/tree', (req, res) => {
    try {
      const repoId = parseRepoId(req.query.repo);
      const repo = REPOS[repoId];
      const entries = walkRepo(repo.dir);
      const files = entries.filter((e) => e.kind === 'file');
      const dirs = entries.filter((e) => e.kind === 'dir');
      const totalBytes = files.reduce((sum, f) => sum + f.size, 0);
      res.json({
        repoId,
        root: repo.name,
        totalFiles: files.length,
        totalDirs: dirs.length,
        totalBytes,
        entries,
      });
    } catch (err) {
      res.status(500).json({ error: err instanceof Error ? err.message : 'Failed to read repository tree' });
    }
  });

  app.get('/api/repo/file', (req, res) => {
    const repoId = parseRepoId(req.query.repo);
    const repo = REPOS[repoId];
    const rawPath = typeof req.query.path === 'string' ? req.query.path : '';
    const resolved = resolveSafePath(repo.dir, rawPath);
    if (!resolved || !fs.existsSync(resolved) || !fs.statSync(resolved).isFile()) {
      res.status(404).json({ error: 'File not found' });
      return;
    }
    const buf = fs.readFileSync(resolved);
    const sha256 = crypto.createHash('sha256').update(buf).digest('hex');
    res.json({
      repoId,
      path: rawPath,
      size: buf.byteLength,
      sha256,
      content: buf.toString('utf8'),
    });
  });

  app.get('/api/repo/verify', async (req, res) => {
    const repoId = parseRepoId(req.query.repo);
    const repo = REPOS[repoId];
    const scriptPath = path.join(repo.dir, repo.audit);
    const cargoBin = path.join(process.env.HOME || '/home/appuser', '.cargo', 'bin');
    const env = { ...process.env, PATH: `${cargoBin}:${process.env.PATH || ''}` };

    const normalizeVerifyPayload = (raw: Record<string, unknown>) => {
      if (typeof raw.static_passed === 'boolean' && Array.isArray(raw.checks)) {
        return { repoId, ...raw };
      }
      const rawChecks = Array.isArray(raw.checks) ? raw.checks : [];
      const checks = rawChecks.map((item, idx) => {
        const c = (item || {}) as Record<string, unknown>;
        const rawStatus = String(c.status || 'NOT RUN').toLowerCase();
        const status: 'pass' | 'fail' | 'not_run' =
          rawStatus === 'pass' ? 'pass' : rawStatus === 'fail' ? 'fail' : 'not_run';
        return {
          id: typeof c.id === 'string' ? c.id : `${repoId}-check-${idx}`,
          title: typeof c.title === 'string' ? c.title : String(c.name || `Check ${idx + 1}`),
          status,
          detail: String(c.detail || ''),
        };
      });
      return {
        repoId,
        root: typeof raw.root === 'string' ? raw.root : repo.dir,
        static_passed: raw.overall !== 'FAIL',
        checks,
        toolchain:
          raw.toolchain && typeof raw.toolchain === 'object'
            ? (raw.toolchain as Record<string, string | null>)
            : {},
      };
    };

    try {
      const { stdout } = await execFileAsync('python3', [scriptPath, '--json'], { timeout: 10_000, env });
      res.json(normalizeVerifyPayload(JSON.parse(stdout)));
    } catch (err: unknown) {
      const execErr = err as { stdout?: string; message?: string };
      if (execErr.stdout) {
        try {
          res.json(normalizeVerifyPayload(JSON.parse(execErr.stdout)));
          return;
        } catch {
          // Fall through to error JSON.
        }
      }
      res.status(500).json({ error: execErr.message || 'Verification script failed' });
    }
  });

  app.get('/api/repo/download', (req, res) => {
    const repoId = parseRepoId(req.query.repo);
    const filename =
      repoId === 'sdk'
        ? 'abanto-dev-sdk-v1.0.tar.gz'
        : 'abanto-universal-v9-phase1.tar.gz';
    sendTarArchive(res, filename, [REPOS[repoId].name]);
  });

  app.get('/api/repo/download-bundle', (_req, res) => {
    sendTarArchive(res, 'abanto-v9-and-dev-sdk-v1.0.tar.gz', ['ABANTO-UNIVERSAL', 'ABANTO-DEV-SDK']);
  });

  if (process.env.NODE_ENV === 'production') {
    const distDir = path.resolve(__dirname, 'dist');
    app.use(express.static(distDir));
    app.get('*', (_req, res) => {
      res.sendFile(path.join(distDir, 'index.html'));
    });
  } else {
    const { createServer: createViteServer } = await import('vite');
    const vite = await createViteServer({
      server: { middlewareMode: true },
      appType: 'spa',
    });
    app.use(vite.middlewares);
  }

  app.listen(PORT, '0.0.0.0', () => {
    console.log(`ABANTO workbench listening on http://localhost:${PORT}`);
  });
}

start();
