import { afterAll, expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { nativePaths } from './paths';

const root = mkdtempSync(join(tmpdir(), 'mirror-paths-'));
afterAll(() => rmSync(root, { recursive: true, force: true }));

test('an installed app finds its backend wherever it was installed', () => {
  const app = join(root, 'Programs', 'ScreenMirror', 'Resources', 'app');
  mkdirSync(join(app, 'bin'), { recursive: true });
  mkdirSync(join(app, 'bun'));
  writeFileSync(join(app, 'bin', 'backend.dll'), '');

  expect(nativePaths(join(app, 'bun'), 'backend.dll')).toEqual({
    projectRoot: app,
    libraryPath: join(app, 'bin', 'backend.dll'),
  });
});

test('a checkout uses the workspace build output', () => {
  const desktop = join(root, 'repo', 'desktopApp');
  expect(nativePaths(join(desktop, 'src', 'bun'), 'backend.dll')).toEqual({
    projectRoot: desktop,
    libraryPath: join(root, 'repo', 'target', 'release', 'backend.dll'),
  });
});
