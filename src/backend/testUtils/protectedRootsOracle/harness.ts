/**
 * The recorder for the Phase 98.2 protected-roots goldens (98.2-03).
 *
 * The oracle test drives the REAL `protectedRootsFor` (with the app paths the real `derivePaths` gives a fake home) over a table of
 * cases and records `{ inputs, roots }` per case under
 * `src-tauri/crates/gamelib-safety/tests/fixtures/golden/protected_roots/<case>.json`. The Rust port
 * (`gamelib_safety::protected_roots_for`) is held to those bytes by `tests/golden_protected_roots.rs`. No expected value is typed by
 * hand: `GAMELIB_WRITE_PROTECTED_ROOTS_GOLDEN=1` writes the goldens from the TypeScript, and the default mode compares against them.
 *
 * The goldens hold `/`-separated paths. `join` is the host's, so on a Windows host the recorded separators are rewritten to `/`;
 * the Rust replay does the same, and the Windows separator itself is covered by a `cfg(windows)` unit test in the crate.
 */
import { join, sep } from 'path'
import type { AppSettings } from 'common/types'
import { derivePaths } from 'backend/process/appPaths'
import { protectedRootsFor } from 'backend/safety/protectedRoots'
import {
  assertManifest,
  syncManifest,
  writeOrCompareGolden,
  type GoldenMode
} from 'backend/testUtils/goldenIo'

/** The family folder under the crate's `tests/fixtures/golden`. */
const FAMILY = 'protected_roots'

const FIXTURES_ROOT = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-safety',
  'tests',
  'fixtures'
)

/** `GAMELIB_WRITE_PROTECTED_ROOTS_GOLDEN=1` writes the goldens, anything else compares. */
function protectedRootsGoldenMode(): GoldenMode {
  return process.env.GAMELIB_WRITE_PROTECTED_ROOTS_GOLDEN === '1'
    ? 'write'
    : 'compare'
}

export interface ProtectedRootsCase {
  /** The golden's file name: a plain name. */
  id: string
  description: string
  userHome: string
  /** Where GameLib's config folder lives; the app folder is derived from it, as at boot. */
  configRoot: string
  /** The two settings the list reads; a missing member is a setting that is not there. */
  settings: { defaultInstallPath?: string; sharedWinePrefix?: string }
}

export interface ProtectedRootsGolden {
  description: string
  inputs: {
    userHome: string
    appFolder: string
    defaultInstallPath?: string
    sharedWinePrefix?: string
  }
  roots: string[]
}

const portable = (path: string): string => path.split(sep).join('/')

export function runProtectedRootsCase(
  testCase: ProtectedRootsCase
): ProtectedRootsGolden {
  const paths = derivePaths({
    appData: testCase.configRoot,
    configRoot: testCase.configRoot,
    home: testCase.userHome,
    userHome: testCase.userHome,
    flatpakHome: testCase.userHome,
    appRoot: '/opt/gamelib',
    assetDir: 'public',
    arch: 'x64',
    tempDir: '/tmp'
  })
  const roots = protectedRootsFor({
    paths,
    config: { getSettings: () => ({ ...testCase.settings }) as AppSettings }
  })
  return {
    description: testCase.description,
    inputs: {
      userHome: testCase.userHome,
      appFolder: portable(paths.appFolder),
      ...testCase.settings
    },
    roots: roots.map(portable)
  }
}

const options = () => ({
  root: FIXTURES_ROOT,
  mode: protectedRootsGoldenMode()
})

export function writeOrCompareProtectedRootsGolden(
  caseId: string,
  golden: ProtectedRootsGolden
): void {
  writeOrCompareGolden(FAMILY, caseId, golden, options())
}

export function syncProtectedRootsManifest(
  caseIds: readonly string[],
  floor: number
): void {
  syncManifest(FAMILY, caseIds, floor, options())
}

export function assertProtectedRootsManifest(
  caseIds: readonly string[],
  floor: number
): void {
  assertManifest(FAMILY, caseIds, floor, options())
}
