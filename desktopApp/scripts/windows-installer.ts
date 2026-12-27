#!/usr/bin/env bun
/**
 * Builds the Windows Setup wizard from the package Electrobun just made.
 *
 *     electrobun build --env=stable && bun run build:installer
 *
 * Electrobun's own Windows installer unpacks and starts the app, with no pages
 * to ask anything on. It also leaves the app itself only as a compressed
 * archive in `artifacts/`, so this unpacks that and hands it to Inno Setup.
 */

import { existsSync } from 'node:fs';
import { mkdir, readdir, rm } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import config from '../electrobun.config';

const desktopRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const artifactsDir = join(desktopRoot, 'artifacts');
const stagingDir = join(desktopRoot, 'build', 'installer');

/** Without any one of these the installed app cannot reach a phone. */
const REQUIRED = [
  'mirror_backend.dll',
  'mirror-usb-setup.exe',
  'wdi-simple.exe',
  'ffplay.exe',
  'avcodec-62.dll',
];

function fail(message: string): never {
  console.error(`✗ ${message}`);
  process.exit(1);
}

function findCompiler(): string {
  const candidates = [
    process.env.ISCC,
    ...[process.env['ProgramFiles(x86)'], process.env.ProgramFiles].map(
      (dir) => dir && join(dir, 'Inno Setup 6', 'ISCC.exe'),
    ),
    process.env.LOCALAPPDATA && join(process.env.LOCALAPPDATA, 'Programs', 'Inno Setup 6', 'ISCC.exe'),
  ];
  const found = candidates.find((path) => path && existsSync(path));
  return found || fail('Inno Setup 6 is not installed (or set ISCC to its ISCC.exe).');
}

function run(command: string[], cwd: string) {
  const { exitCode } = Bun.spawnSync(command, { cwd, stdout: 'inherit', stderr: 'inherit' });
  if (exitCode !== 0) fail(`${command[0]} exited with ${exitCode}`);
}

/** Unpacks the app and returns the directory holding `bin` and `Resources`. */
async function unpackApp(): Promise<string> {
  const archives = existsSync(artifactsDir)
    ? (await readdir(artifactsDir)).filter((name) => name.endsWith('.tar.zst'))
    : [];
  if (archives.length !== 1) {
    fail(`Expected one .tar.zst in ${artifactsDir}, found ${archives.length}. Run electrobun build first.`);
  }

  await rm(stagingDir, { recursive: true, force: true });
  await mkdir(stagingDir, { recursive: true });
  const packed = await Bun.file(join(artifactsDir, archives[0])).arrayBuffer();
  await Bun.write(join(stagingDir, 'app.tar'), await Bun.zstdDecompress(packed));
  // Windows' own tar: one from Git or MSYS2 reads `C:` as a remote host.
  run([join(process.env.SystemRoot ?? 'C:\\Windows', 'System32', 'tar.exe'), '-xf', 'app.tar'], stagingDir);

  const folder = (await readdir(stagingDir, { withFileTypes: true })).find((e) => e.isDirectory());
  return folder ? join(stagingDir, folder.name) : fail('The package archive holds no app folder.');
}

if (process.platform !== 'win32') fail('The Setup wizard can only be built on Windows.');

const compiler = findCompiler();
const appDir = await unpackApp();
const missing = REQUIRED.filter((name) => !existsSync(join(appDir, 'Resources', 'app', 'bin', name)));
if (missing.length > 0) fail(`The package lacks ${missing.join(', ')}; run build:bundle.`);

const { version } = config.app;
run(
  [
    compiler,
    '/Qp',
    `/DAppVersion=${version}`,
    // Windows' file version has to be numeric: 1.2.0-beta.1 becomes 1.2.0.
    `/DFileVersion=${version.split('-')[0]}`,
    `/DAppSource=${appDir}`,
    `/O${artifactsDir}`,
    join(desktopRoot, 'installer', 'windows', 'setup.iss'),
  ],
  desktopRoot,
);
console.log(`✓ Setup wizard → ${join(artifactsDir, `ScreenMirror-Setup-${version}.exe`)}`);
