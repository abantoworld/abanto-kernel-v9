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

const REPO_ROOT = path.resolve(__dirname, 'ABANTO-UNIVERSAL');
const PORT = Number(process.env.PORT) || 3000;

interface RepoEntry {
  path: string;
  name: string;
  kind: 'file' | 'dir';
  size: number;
  sha256?: string;
  phaseStatus?: 'authored' | 'skeleton' | 'config' | 'doc' | 'empty';
}

function classifyFile(relPath: string, content: string): RepoEntry['phaseStatus'] {
  if (relPath.endsWith('.gitkeep')) return 'empty';
  if (relPath.endsWith('.md')) return 'doc';
  if (relPath.endsWith('Cargo.toml') || relPath.endsWith('.toml') || relPath.endsWith('.json') || relPath.endsWith('.ld')) {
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

function resolveSafePath(relPath: string): string | null {
  if (!relPath || relPath.includes('\0') || path.isAbsolute(relPath)) return null;
  const resolved = path.resolve(REPO_ROOT, relPath);
  if (!resolved.startsWith(REPO_ROOT + path.sep)) return null;
  return resolved;
}

async function start() {
  const app = express();

  app.get('/api/repo/tree', (_req, res) => {
    try {
      const entries = walkRepo(REPO_ROOT);
      const files = entries.filter((e) => e.kind === 'file');
      const dirs = entries.filter((e) => e.kind === 'dir');
      const totalBytes = files.reduce((sum, f) => sum + f.size, 0);
      res.json({
        root: 'ABANTO-UNIVERSAL',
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
    const rawPath = typeof req.query.path === 'string' ? req.query.path : '';
    const resolved = resolveSafePath(rawPath);
    if (!resolved || !fs.existsSync(resolved) || !fs.statSync(resolved).isFile()) {
      res.status(404).json({ error: 'File not found' });
      return;
    }
    const buf = fs.readFileSync(resolved);
    const sha256 = crypto.createHash('sha256').update(buf).digest('hex');
    res.json({
      path: rawPath,
      size: buf.byteLength,
      sha256,
      content: buf.toString('utf8'),
    });
  });

  app.get('/api/repo/verify', async (_req, res) => {
    const scriptPath = path.join(REPO_ROOT, 'tools', 'build', 'verify-phase1.py');
    try {
      const { stdout } = await execFileAsync('python3', [scriptPath, '--json'], { timeout: 10_000 });
      res.json(JSON.parse(stdout));
    } catch (err: unknown) {
      const execErr = err as { stdout?: string; message?: string };
      if (execErr.stdout) {
        try {
          res.json(JSON.parse(execErr.stdout));
          return;
        } catch {
          // Fall through to error JSON.
        }
      }
      res.status(500).json({ error: execErr.message || 'Verification script failed' });
    }
  });

  app.get('/api/repo/download', (_req, res) => {
    res.setHeader('Content-Type', 'application/gzip');
    res.setHeader('Content-Disposition', 'attachment; filename="abanto-universal-v9-phase1.tar.gz"');
    const tarPath = '/usr/bin/tar';
    const child = execFile(
      tarPath,
      ['-czf', '-', '-C', __dirname, 'ABANTO-UNIVERSAL'],
      { maxBuffer: 64 * 1024 * 1024, encoding: 'buffer' },
      (err, stdout) => {
        if (err) {
          if (!res.headersSent) {
            res.status(500).json({ error: 'Failed to create archive' });
          } else {
            res.end();
          }
          return;
        }
        res.end(stdout);
      },
    );
    child.on('error', () => {
      if (!res.headersSent) res.status(500).json({ error: 'Archive command unavailable' });
    });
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
    console.log(`ABANTO Universal workbench listening on http://localhost:${PORT}`);
  });
}

start();
