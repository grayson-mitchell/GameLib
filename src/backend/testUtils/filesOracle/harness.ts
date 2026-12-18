/**
 * The recorder for the Phase 98 files goldens (98-08).
 *
 * An oracle test drives the REAL TypeScript the files family used (`assertContainedPath`, `isLaunchableBundle`, ...) over a table of
 * cases and records what it did as a golden under
 * `src-tauri/crates/gamelib-app/tests/fixtures/golden/files/<case>.json`. The Rust port (`gamelib_app::files`) is held to those bytes
 * by `tests/golden_files.rs`. No expected value is typed by hand: `GAMELIB_WRITE_FILES_GOLDEN=1` writes the goldens from the
 * TypeScript, and the default mode compares against them, so a hand edit of a golden fails the compare run. `deltas.json` is written
 * by a person: it names a deliberate Rust difference with its reason.
 *
 * Every golden carries a `kind` the Rust replay dispatches on. The path flavour a case names is real, not the host's: the
 * containment recorder loads the guard over `path.posix` or `path.win32`, so a Windows case records on any machine.
 */
import nodePath from 'node:path'
import { join } from 'path'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'
import type {
  assertContainedPath,
  PathContainmentError
} from 'backend/sidecar/rendererPathGuard'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'files'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-app',
  'tests',
  'fixtures'
)

/** `GAMELIB_WRITE_FILES_GOLDEN=1` writes the goldens, anything else compares. */
function filesGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_FILES_GOLDEN === '1' ? 'write' : 'compare'
}

export type PathFlavour = 'posix' | 'win32'

export interface ContainmentCase {
  /** The golden's file name: a plain name. */
  id: string
  description: string
  flavour: PathFlavour
  root: string
  candidate: string
}

export interface ContainmentGolden {
  kind: 'contained_path'
  description: string
  flavour: PathFlavour
  root: string
  candidate: string
  result: { ok: string } | { refused: 'escapes' }
}

interface Guard {
  assertContainedPath: typeof assertContainedPath
  PathContainmentError: typeof PathContainmentError
}

/** `rendererPathGuard` loaded over one flavour of `node:path`, whatever the host. */
function loadGuard(flavour: PathFlavour): Guard {
  let guard: Guard | undefined
  const flavoured = flavour === 'win32' ? nodePath.win32 : nodePath.posix
  jest.isolateModules(() => {
    jest.doMock('node:path', () => flavoured)
    jest.doMock('path', () => flavoured)
    // eslint-disable-next-line @typescript-eslint/no-require-imports -- jest.isolateModules needs a synchronous require
    guard = require('backend/sidecar/rendererPathGuard') as Guard
  })
  jest.dontMock('node:path')
  jest.dontMock('path')
  if (!guard) throw new Error('rendererPathGuard did not load')
  return guard
}

/** Runs one containment case through the real `assertContainedPath` and records the resolved path or the refusal. */
export function runContainmentCase(
  testCase: ContainmentCase
): ContainmentGolden {
  const guard = loadGuard(testCase.flavour)
  let result: ContainmentGolden['result']
  try {
    result = {
      ok: guard.assertContainedPath(
        testCase.root,
        testCase.candidate,
        'showConfigFileInFolder'
      )
    }
  } catch (error) {
    if (!(error instanceof guard.PathContainmentError)) throw error
    result = { refused: 'escapes' }
  }
  return {
    kind: 'contained_path',
    description: testCase.description,
    flavour: testCase.flavour,
    root: testCase.root,
    candidate: testCase.candidate,
    result
  }
}

export function writeOrCompareFilesGolden(id: string, golden: unknown): void {
  writeOrCompareGolden(FAMILY, id, golden, {
    root: FIXTURES_ROOT,
    mode: filesGoldenMode()
  })
}

/** Write mode: records `{ count, floor }` and drops goldens no case produces. Compare mode does nothing. */
export function syncFilesManifest(
  caseIds: readonly string[],
  defaultFloor: number
): void {
  syncManifest(FAMILY, caseIds, defaultFloor, {
    root: FIXTURES_ROOT,
    mode: filesGoldenMode()
  })
}

/** The vacuous-pass guard: the case list is at or above `minFloor` and the folder holds one golden per case. */
export function assertFilesManifest(
  caseIds: readonly string[],
  minFloor: number
): void {
  assertManifest(FAMILY, caseIds, minFloor, {
    root: FIXTURES_ROOT,
    mode: filesGoldenMode()
  })
}
