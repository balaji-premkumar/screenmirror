/** Where the native files are, for a packaged app and for a source checkout. */

import { existsSync } from 'node:fs';
import { join } from 'node:path';

export interface NativePaths {
  /** What the backend resolves `bin/` against: ffplay and the OBS plugin. */
  projectRoot: string;
  libraryPath: string;
}

/**
 * @param bunDir The directory this code runs from: `src/bun` in a checkout,
 *   `Resources/app/bun` in a package.
 *
 * A package has `bin/` beside `bun/` and a checkout does not, so the file
 * itself decides. Looking for `build` in the path was right only on the machine
 * that built the app: once installed, there was no such folder, and the app
 * looked for its backend in a source tree that did not exist.
 */
export function nativePaths(bunDir: string, libraryName: string): NativePaths {
  const packaged = join(bunDir, '..', 'bin', libraryName);
  if (existsSync(packaged)) {
    return { projectRoot: join(bunDir, '..'), libraryPath: packaged };
  }
  const projectRoot = join(bunDir, '..', '..');
  // Cargo puts workspace output in the repository root's `target/`.
  return { projectRoot, libraryPath: join(projectRoot, '..', 'target', 'release', libraryName) };
}
