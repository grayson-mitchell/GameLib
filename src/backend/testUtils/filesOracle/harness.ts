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
import {
  mkdirSync,
  mkdtempSync,
  rmSync,
  symlinkSync,
  writeFileSync
} from 'node:fs'
import { tmpdir } from 'node:os'
import nodePath from 'node:path'
import { dirname, join } from 'path'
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
import type {
  classifyFolderTarget,
  isLaunchableBundle
} from 'backend/sidecar/openPolicy'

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

type PathFlavour = 'posix' | 'win32'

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

/**
 * Loads one module (through `load`, a synchronous require) over one flavour of `node:path`, whatever the host, plus any further stubs.
 * The one place this harness mocks a module: a single call site, so the backend DI ceiling for this file stays at 1.
 */
function loadOverPath<T>(
  flavour: PathFlavour,
  load: () => T,
  stubs: Record<string, () => unknown> = {}
): T {
  const flavoured = flavour === 'win32' ? nodePath.win32 : nodePath.posix
  const mocks: Record<string, () => unknown> = {
    'node:path': () => flavoured,
    path: () => flavoured,
    ...stubs
  }
  let loaded: T | undefined
  jest.isolateModules(() => {
    for (const [name, factory] of Object.entries(mocks)) {
      jest.doMock(name, factory)
    }
    loaded = load()
  })
  for (const name of Object.keys(mocks)) jest.dontMock(name)
  if (loaded === undefined) throw new Error('the module did not load')
  return loaded
}

interface Guard {
  assertContainedPath: typeof assertContainedPath
  PathContainmentError: typeof PathContainmentError
}

/** `rendererPathGuard` loaded over one flavour of `node:path`, whatever the host. */
function loadGuard(flavour: PathFlavour): Guard {
  return loadOverPath(
    flavour,
    // eslint-disable-next-line @typescript-eslint/no-require-imports -- jest.isolateModules needs a synchronous require
    () => require('backend/sidecar/rendererPathGuard') as Guard
  )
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

interface OpenPolicy {
  classifyFolderTarget: typeof classifyFolderTarget
  isLaunchableBundle: typeof isLaunchableBundle
}

/**
 * `openPolicy` loaded over one flavour of `node:path`, whatever the host. Its logger is replaced by a stub: the policy logs a fixed
 * line per refusal, which this recorder does not record, and the real logger's module graph is not a path-flavour-neutral load.
 */
function loadOpenPolicy(flavour: PathFlavour): OpenPolicy {
  return loadOverPath(
    flavour,
    // eslint-disable-next-line @typescript-eslint/no-require-imports -- jest.isolateModules needs a synchronous require
    () => require('backend/sidecar/openPolicy') as OpenPolicy,
    {
      'backend/logger': () => ({
        logWarning: () => undefined,
        LogPrefix: { Backend: 'Backend' }
      })
    }
  )
}

export interface BundleCase {
  id: string
  description: string
  name: string
}

export interface BundleGolden {
  kind: 'is_launchable_bundle'
  description: string
  name: string
  bundle: boolean
}

/** Runs one name through the real `isLaunchableBundle`. */
export function runBundleCase(testCase: BundleCase): BundleGolden {
  return {
    kind: 'is_launchable_bundle',
    description: testCase.description,
    name: testCase.name,
    bundle: loadOpenPolicy('posix').isLaunchableBundle(testCase.name)
  }
}

/** One entry of the tree a classification case needs under its temporary root. */
export interface TreeEntry {
  path: string
  type: 'dir' | 'file' | 'symlink'
  /** For a symlink: the entry it points to, relative to the root. */
  target?: string
}

export interface ClassifyCase {
  id: string
  description: string
  flavour: PathFlavour
  /** The renderer's path; `{root}` stands for the temporary root the tree is built under. */
  path: string
  tree: TreeEntry[]
  /** The case needs a symlink, which a Windows replay may not be allowed to create. */
  unixOnly?: boolean
}

export interface ClassifyGolden {
  kind: 'classify_folder_target'
  description: string
  flavour: PathFlavour
  path: string
  tree: TreeEntry[]
  unixOnly: boolean
  outcome: 'open' | 'reveal' | 'shape' | 'missing'
}

function buildTree(root: string, tree: TreeEntry[]): void {
  for (const entry of tree) {
    const at = join(root, entry.path)
    if (entry.type === 'dir') {
      mkdirSync(at, { recursive: true })
    } else if (entry.type === 'file') {
      mkdirSync(dirname(at), { recursive: true })
      writeFileSync(at, 'x')
    } else {
      mkdirSync(dirname(at), { recursive: true })
      symlinkSync(join(root, entry.target ?? ''), at)
    }
  }
}

/** Runs one case through the real `classifyFolderTarget` over a temporary tree and records open, reveal or the refusal category. */
export async function runClassifyCase(
  testCase: ClassifyCase
): Promise<ClassifyGolden> {
  const root = mkdtempSync(join(tmpdir(), 'gamelib-files-oracle-'))
  try {
    buildTree(root, testCase.tree)
    const policy = loadOpenPolicy(testCase.flavour)
    let outcome: ClassifyGolden['outcome']
    try {
      outcome = await policy.classifyFolderTarget(
        testCase.path.split('{root}').join(root),
        'openFolder'
      )
    } catch (error) {
      const message = error instanceof Error ? error.message : ''
      if (message === 'open policy: invalid path') outcome = 'shape'
      else if (message === 'open policy: path does not exist')
        outcome = 'missing'
      else throw error
    }
    return {
      kind: 'classify_folder_target',
      description: testCase.description,
      flavour: testCase.flavour,
      path: testCase.path,
      tree: testCase.tree,
      unixOnly: testCase.unixOnly ?? false,
      outcome
    }
  } finally {
    rmSync(root, { recursive: true, force: true })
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
