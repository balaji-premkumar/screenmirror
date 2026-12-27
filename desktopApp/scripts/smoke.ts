#!/usr/bin/env bun
/**
 * Starts the packaged app from outside the repository and waits for the
 * backend to report that it is running.
 *
 *     bun run scripts/smoke.ts            unpacks the package in artifacts/
 *     bun run scripts/smoke.ts <folder>   uses an installed copy
 *
 * A build can succeed and still be unusable once installed: v1.0.0 looked for
 * its backend where only the build machine had it. Only running it shows that.
 */

import { existsSync } from 'node:fs';
import { mkdtemp, readdir, readFile, rm } from 'node:fs/promises';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const TIMEOUT_MS = 45_000;
/**
 * Logged once the backend is loaded and its USB thread is up. GitHub's Linux
 * machines have no USB bus, so there the thread reports that instead, and the
 * app has to stay up without one.
 */
const STARTED =
  process.platform === 'linux'
    ? /"system\.discovery\.(started|context_failed)"/
    : /"system\.discovery\.started"/;

const artifactsDir = resolve(dirname(fileURLToPath(import.meta.url)), '..', 'artifacts');
const logFile = join(homedir(), '.mirror_stream', 'logs', 'mirror_rust.log.json');
const windows = process.platform === 'win32';

async function unpack(): Promise<string> {
  const archive = (await readdir(artifactsDir)).find((name) => name.endsWith('.tar.zst'));
  if (!archive) throw new Error(`No .tar.zst in ${artifactsDir}`);
  const dir = await mkdtemp(join(tmpdir(), 'mirror smoke '));
  const packed = await Bun.file(join(artifactsDir, archive)).arrayBuffer();
  await Bun.write(join(dir, 'app.tar'), await Bun.zstdDecompress(packed));
  const tar = windows ? join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'tar.exe') : 'tar';
  const { exitCode } = Bun.spawnSync([tar, '-xf', 'app.tar'], { cwd: dir, stderr: 'inherit' });
  if (exitCode !== 0) throw new Error(`tar exited with ${exitCode}`);
  return dir;
}

async function findLauncher(root: string): Promise<string> {
  const name = windows ? 'launcher.exe' : 'launcher';
  const files = await readdir(root, { recursive: true, withFileTypes: true });
  const found = files.find((entry) => entry.isFile() && entry.name === name);
  if (!found) throw new Error(`No ${name} under ${root}`);
  return join(found.parentPath, name);
}

const launcher = await findLauncher(process.argv[2] ? resolve(process.argv[2]) : await unpack());
console.log(`Starting ${launcher}`);

// Only this run's log counts.
await rm(logFile, { force: true });
const app = Bun.spawn([launcher], { cwd: dirname(launcher), stdout: 'inherit', stderr: 'inherit' });

const deadline = Date.now() + TIMEOUT_MS;
let started = false;
while (!started && Date.now() < deadline) {
  await Bun.sleep(500);
  started = existsSync(logFile) && STARTED.test(await readFile(logFile, 'utf8'));
}
// Still up a few seconds later, not just long enough to write one line.
if (started) await Bun.sleep(5_000);
const exited = app.exitCode !== null;

if (existsSync(logFile)) console.log(await readFile(logFile, 'utf8'));
if (!exited) {
  if (windows) Bun.spawnSync(['taskkill', '/PID', String(app.pid), '/T', '/F']);
  else app.kill();
}

if (!started) console.error('✗ The backend never started.');
else if (exited) console.error(`✗ The app exited by itself (${app.exitCode}).`);
else console.log('✓ The packaged app starts and its backend runs.');
process.exit(started && !exited ? 0 : 1);
