/**
 * The clone core oracle (Phase 97.1-04, D-07, D-08): the `clone` golden family the Rust `clone::{detect, verify, sign, fs,
 * runner_settings}` modules are held to (record before port, 95 D-03). It drives the real `runnerCrossover.ts`,
 * `runnerVerify.ts`, `runnerEntitlements.ts`, `overlayRunnerClone.ts` and `bridgeBottle.ts` exports over a fake HOME and
 * the scripted tool runner of `steamBridgeOracle/drmRig.ts`: no process runs, no real CrossOver is read.
 *
 * A step records `{ op, input, result, spawns, files }`; `spawns` is every tool call in order as `{ argv, timeoutMs, reply }`
 * (`argv` is `[tool, ...args]`), and a case's `seed` carries the clone tree (`files`, plus `config.modes`, `config.links`,
 * `config.mtimes`, `config.dirs`, and the `config.standIn` the detect cases use).
 *
 * The one stand-in. The pinned ntdll row is keyed by the REAL clean ntdll's sha256, which a synthetic file cannot have.
 * A detect case therefore seeds a text ntdll and hands the TypeScript's `findRow` seam a finder that maps that file's sha256
 * to the pinned clean sha256 (`config.standIn.sha256`); every other hash looks up the pinned table as it is. The Rust replay
 * hands `detect_crossover_with` the same finder. The row, the allowlist and the patched hash the answer carries are the
 * pinned ones.
 *
 * - `detect_crossover`: `input` is `{ policy, binDir, appFolder, platform }` (`policy` is `drm` or `overlay`); `result` is
 *   `{ status: 'ok', appPath, cxRoot, binDir, crossoverBuild, ... }` (DRM adds `cleanNtdllSha256`, `rowBuild`,
 *   `patchedSha256` and `supportedBuilds`) or `{ status: 'error', step, cause }`;
 * - `read_crossover_bundle_version`: `input` is `{ appPath }`, `result` is `{ status, value }`;
 * - `crossover_build_pattern`: `input` is `{ value }`, `result` is whether it is a CrossOver build;
 * - `verify_runner`: `input` is `{ policy, runnerDir, expect }`; `result` is `{ ok: true, ready }` (the ready shape the
 *   `runFront` of each policy builds for a cached clone, `source: 'cache'`) or `{ ok: false, reason }`;
 * - `dump_loader_entitlements`: `input` is `{ loader }`, `result` is the keys or `null`;
 * - `resign_loader`: `input` is `{ loader, partial, mode }`; `result` is `{ ok: true, keys, plist }` (the entitlements plist
 *   text and mode as the sign call found it on disk) or `{ ok: false, cause }`;
 * - `scrub_clone_xattrs`: `input` is `{ dest }`, `result` is `{ ok: true, provenanceRemaining }` or `{ ok: false, cause }`;
 * - `is_path_in_use`: `input` is `{ dir }`, `result` is a boolean;
 * - `safe_remove`, `remove_inside`: `input` is `{ root, target }`, `result` is a boolean (`null` for `remove_inside`);
 * - `drm_runner_wine_installation`: `input` is `{ runner, kind }`, `result` is the installation or `null`;
 * - `drm_runner_settings`: `input` is `{ appId, kind, runner, global, crossoverWine }`, `result` is the bridge bottle
 *   settings reduced to the members the runner decides, or `{ status: 'refused' }` for a bad app id or runner.
 *
 * - `ensure_runner` (97.1-05): one build of a runner for either policy, through `ensureRunnerClone` and
 *   `ensureOverlayRunnerClone`, over a fake HOME and the scripted tools, whose `cp` does what `cp` does to the disk
 *   (`cpReply`, the effect named on the recorded reply). `input` is `{ policy, appFolder, crossover, componentDir, patch,
 *   suffixes }`: the installed CrossOver (DRM adds `cleanNtdllSha256`, the clean ntdll the clone is checked against, and
 *   `patchedSha256`, the hash the stand-in patch is pinned to), the component directory (DRM only), what the stand-in ntdll
 *   patch answers (a synthetic ntdll cannot earn the real row; `{ status: 'patched', text }` or `{ status: 'refused',
 *   reason }`) and the names `mkdtemp` hands out for the partial directory, in order. `result` is `{ status: 'ok', ready,
 *   markerMode, patchCall }` (`ready` is the ready shape the policy's front builds, with the pruned lists for the DRM policy
 *   only; `markerMode` is the written marker's mode when the runner was built; `patchCall` is what the patch was handed) or
 *   `{ status: 'error', step, cause }`. The step's `tree` is the manifest of what is under the fake HOME's `Applications`
 *   and `Library`: the clone left exactly this and the installed CrossOver is as it was. The pruned lists are sorted (the
 *   TypeScript's order is the directory's).
 *
 * Where the TypeScript's answer carries a path or an engine's own error text (`ENOENT: ...`), the Rust answers a fixed word
 * and the case is a named delta in `golden_clone.rs` (T-28-04); no other difference is allowed.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { createHash } from 'crypto'
import { existsSync, promises as fsp, readFileSync, statSync } from 'fs'
import { join } from 'path'
import {
  CROSSOVER_BUILD_RE,
  NTDLL_REL,
  RUNNER_TIMEOUTS,
  detectAllowedCrossover,
  isPathInUse,
  readCrossoverBundleVersion,
  removeInside,
  safeRemove,
  type CrossoverAllowed
} from 'backend/storeManagers/steam/bridge/drm/runnerCrossover'
import {
  NTDLL_PATCH_ROWS,
  findNtdllPatchRow,
  type NtdllPatchRow
} from 'backend/storeManagers/steam/bridge/drm/ntdllPatchTable'
import {
  RUNNER_MARKER_FILE,
  readyFor,
  verifyRunnerClone,
  type RunnerComponentInput,
  type RunnerReady
} from 'backend/storeManagers/steam/bridge/drm/runnerVerify'
import { createRunnerCloneFlights } from 'backend/storeManagers/steam/bridge/drm/runnerClone'
import {
  DYLD_ENTITLEMENT,
  STOCK_LOADER_ENTITLEMENTS,
  createRunnerEntitlementSigner,
  dumpLoaderEntitlements,
  scrubCloneXattrs,
  type RunnerEntitlementSigner
} from 'backend/storeManagers/steam/bridge/drm/runnerEntitlements'
import {
  createOverlayRunnerCloneFlights,
  detectCrossoverForOverlay,
  verifyOverlayRunnerClone,
  type OverlayCrossover
} from 'backend/storeManagers/steam/bridge/overlay/overlayRunnerClone'
import {
  DRM_LAUNCH_FORM,
  createDrmBridgeRunners,
  drmRunnerWineInstallation,
  getDrmBridgeBottleSettings,
  type BridgeBottleDeps,
  type BridgeRunnerKind,
  type DrmBridgeRunner
} from 'backend/storeManagers/steam/bridgeBottle'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenSeed,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import { bottlesManifest } from 'backend/testUtils/steamBridgeOracle/fixtureTrees'
import {
  cpReply,
  createCloneRig,
  seedCloneTree,
  toolReply,
  type CloneRig,
  type CloneTreeSeed
} from 'backend/testUtils/steamBridgeOracle/drmRig'
import type { GameSettings, WineInstallation } from 'common/types'
import type { RunToolResult } from 'common/types/engine'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'clone'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const CLONE_FLOOR = 268

const ID = (name: string): string => `${FAMILY}--${name}`

const sha256 = (text: string): string =>
  createHash('sha256').update(text).digest('hex')

// ---------------------------------------------------------------------------------------------
// The world: paths, texts and markers
// ---------------------------------------------------------------------------------------------

const BUILD = '26.3.0.39832'

/** The installed CrossOver, inside the fake HOME. */
const APP = 'Applications/CrossOver.app'
const CX = `${APP}/Contents/SharedSupport/CrossOver`
const BIN = `${CX}/bin`
const NTDLL_FILE = `${CX}/${NTDLL_REL.split('\\').join('/')}`

/** GameLib's app folder, the DRM and overlay runner roots, and the clones themselves. */
const APPF = 'Library/Application Support/GameLib'
const DRM_RUNNERS = `${APPF}/steam-bridge/drm/runners`
const OVERLAY_RUNNERS = `${APPF}/steam-bridge/overlay/runners`
const DRM_RUNNER = `${DRM_RUNNERS}/crossover-${BUILD}`
const OVERLAY_RUNNER = `${OVERLAY_RUNNERS}/crossover-${BUILD}`
const COMPONENT = `${APPF}/steam-bridge/drm/component/steamclient-layer-cx${BUILD}`
const COMPONENT_ID = `steamclient-layer-cx${BUILD}`

/** The text of the synthetic clean ntdll the detect cases seed. */
const SYNTHETIC_NTDLL = 'synthetic clean ntdll for the 97.1 detect cases'

/** The pinned row: what the stand-in finder maps the synthetic file's hash to. */
const PINNED = ((): NtdllPatchRow => {
  const row = NTDLL_PATCH_ROWS[BUILD]
  if (!row) throw new Error('the pinned ntdll row is missing')
  return row
})()

const WINE_INF_SECONDS = 1_700_000_000
const SIX_KEYS = [...STOCK_LOADER_ENTITLEMENTS, DYLD_ENTITLEMENT]

/** The `codesign -d --entitlements - --xml` text of a loader holding `keys` (each `true`). */
const dumpXml = (keys: readonly string[], extra = ''): string =>
  '<?xml version="1.0" encoding="UTF-8"?>\n' +
  '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n' +
  '<plist version="1.0">\n<dict>\n' +
  keys.map((k) => `\t<key>${k}</key>\n\t<true/>\n`).join('') +
  extra +
  '</dict>\n</plist>\n'

const dumpOk = (keys: readonly string[]): RunToolResult =>
  toolReply.ok(dumpXml(keys))

/** One tool-run answer: a result, or a function of the argv. */
type Reply = RunToolResult | ((argv: string[]) => RunToolResult)

interface Ctx {
  home: string
  rig: CloneRig
  /** The plist the last `resign_loader` sign call found on disk. */
  lastPlist: { text: string; mode: number } | null
  /** A scripted sign answer that also reads the entitlements plist the TypeScript wrote for it. */
  signReply(reply: RunToolResult): Reply
  detect(
    policy: 'drm' | 'overlay',
    opts: {
      binDir: string | null
      appFolder?: string
      platform?: 'darwin' | 'linux'
    }
  ): Promise<void>
  bundleVersion(appPath: string): Promise<void>
  buildPattern(value: string): void
  verifyDrm(w: DrmWorld): Promise<void>
  verifyOverlay(): Promise<void>
  dump(loader: string): Promise<void>
  resign(
    loader: string,
    partial: string,
    mode: 'strict' | 'derived'
  ): Promise<void>
  scrub(dest: string): Promise<void>
  inUse(dir: string): Promise<void>
  safeRemove(root: string, target: string): Promise<void>
  removeInside(root: string, target: string): Promise<void>
  runnerInstallation(runner: DrmBridgeRunner, kind: BridgeRunnerKind): void
  runnerSettings(input: RunnerSettingsInput): void
  ensure(opts: EnsureOpts): Promise<void>
}

interface CloneCase {
  id: string
  tag?: GateTag
  seed: CloneTreeSeed
  run(c: Ctx): Promise<void>
}

/** The stand-in finder: the synthetic file's hash is the pinned clean hash, every other hash is looked up as it is. */
const standInFinder = (build: string, sha: string) =>
  findNtdllPatchRow(
    build,
    sha === sha256(SYNTHETIC_NTDLL) ? PINNED.cleanSha256 : sha
  )

// ---------------------------------------------------------------------------------------------
// Detect cases
// ---------------------------------------------------------------------------------------------

const standIn = { standIn: { sha256: sha256(SYNTHETIC_NTDLL) } }

/** A detect case over the installed CrossOver, whose plutil answers `reply` (or is not asked: `null`). */
function detectCase(
  name: string,
  opts: {
    reply: RunToolResult | null
    policy?: 'drm' | 'overlay'
    binDir?: string | null
    appFolder?: string
    platform?: 'darwin' | 'linux'
    files?: Record<string, string>
    links?: Record<string, string>
  }
): CloneCase {
  return {
    id: ID(name),
    seed: {
      files: opts.files ?? { [NTDLL_FILE]: SYNTHETIC_NTDLL },
      ...(opts.links ? { links: opts.links } : {}),
      extra: standIn
    },
    run: async (c) => {
      if (opts.reply) c.rig.script(opts.reply)
      await c.detect(opts.policy ?? 'drm', {
        binDir:
          opts.binDir === undefined
            ? join(c.home, BIN)
            : opts.binDir === null
              ? null
              : join(c.home, opts.binDir),
        ...(opts.appFolder ? { appFolder: join(c.home, opts.appFolder) } : {}),
        ...(opts.platform ? { platform: opts.platform } : {})
      })
    }
  }
}

const GOOD = toolReply.ok(`${BUILD}\n`)

const detectCases: CloneCase[] = [
  detectCase('detect-drm-allowed', { reply: GOOD }),
  detectCase('detect-drm-version-is-trimmed', {
    reply: toolReply.ok(`  ${BUILD} \n\n`)
  }),
  detectCase('detect-drm-unsupported-build', {
    reply: toolReply.ok('26.4.0.1\n')
  }),
  detectCase('detect-drm-unrecognised-ntdll', {
    reply: GOOD,
    files: { [NTDLL_FILE]: 'some other ntdll the table does not know' }
  }),
  detectCase('detect-drm-invalid-version', { reply: toolReply.ok('banana\n') }),
  detectCase('detect-drm-invalid-version-is-cut-at-forty', {
    reply: toolReply.ok(`${'v'.repeat(60)}\n`)
  }),
  detectCase('detect-drm-unreadable-plist', {
    reply: toolReply.failed(1, 'plutil: error')
  }),
  detectCase('detect-drm-plutil-timeout', { reply: toolReply.timedOut() }),
  detectCase('detect-drm-plutil-aborted', { reply: toolReply.aborted() }),
  detectCase('detect-drm-ntdll-missing', {
    reply: GOOD,
    files: { [`${CX}/share/wine/wine.inf`]: 'inf' }
  }),
  detectCase('detect-drm-ntdll-is-a-link', {
    reply: GOOD,
    files: { [`${CX}/elsewhere.dll`]: SYNTHETIC_NTDLL },
    links: { [NTDLL_FILE]: 'elsewhere.dll' }
  }),
  detectCase('detect-drm-not-found', { reply: null, binDir: null }),
  detectCase('detect-drm-unexpected-location', {
    reply: null,
    binDir: 'Applications/Other/bin'
  }),
  detectCase('detect-drm-not-an-app-bundle', {
    reply: null,
    binDir: 'Applications/CrossOver/Contents/SharedSupport/CrossOver/bin'
  }),
  detectCase('detect-drm-not-macos', { reply: null, platform: 'linux' }),
  detectCase('detect-drm-inside-the-runners-directory', {
    reply: null,
    appFolder: APPF,
    binDir: `${DRM_RUNNERS}/CrossOver.app/Contents/SharedSupport/CrossOver/bin`
  }),
  detectCase('detect-drm-beside-the-runners-directory', {
    reply: GOOD,
    appFolder: APPF
  }),
  detectCase('detect-overlay-allowed', { reply: GOOD, policy: 'overlay' }),
  detectCase('detect-overlay-any-build', {
    reply: toolReply.ok('27.1.0.40001\n'),
    policy: 'overlay'
  }),
  detectCase('detect-overlay-needs-no-ntdll', {
    reply: GOOD,
    policy: 'overlay',
    files: { [`${CX}/share/wine/wine.inf`]: 'inf' }
  }),
  detectCase('detect-overlay-invalid-version', {
    reply: toolReply.ok('banana\n'),
    policy: 'overlay'
  }),
  detectCase('detect-overlay-unreadable-plist', {
    reply: toolReply.failed(1),
    policy: 'overlay'
  }),
  detectCase('detect-overlay-not-found', {
    reply: null,
    policy: 'overlay',
    binDir: null
  }),
  detectCase('detect-overlay-unexpected-location', {
    reply: null,
    policy: 'overlay',
    binDir: 'Applications/Other/bin'
  }),
  detectCase('detect-overlay-not-macos', {
    reply: null,
    policy: 'overlay',
    platform: 'linux'
  }),
  detectCase('detect-overlay-inside-the-runners-directory', {
    reply: null,
    policy: 'overlay',
    appFolder: APPF,
    binDir: `${OVERLAY_RUNNERS}/CrossOver.app/Contents/SharedSupport/CrossOver/bin`
  }),
  {
    id: ID('bundle-version-ok'),
    seed: {},
    run: async (c) => {
      c.rig.script(GOOD)
      await c.bundleVersion(APP)
    }
  },
  {
    id: ID('bundle-version-invalid'),
    seed: {},
    run: async (c) => {
      c.rig.script(toolReply.ok('26.3\n'))
      await c.bundleVersion(APP)
    }
  },
  {
    id: ID('bundle-version-unreadable'),
    seed: {},
    run: async (c) => {
      c.rig.script(toolReply.failed(1))
      await c.bundleVersion(APP)
      c.rig.script(toolReply.timedOut())
      await c.bundleVersion(APP)
    }
  },
  {
    id: ID('build-pattern'),
    seed: {},
    run: (c) => {
      for (const value of [
        '26.3.0',
        '26.3.0.39832',
        '1.2.3.4.5',
        '1234.123456.123456',
        '26.3',
        '26',
        '1.2.3.4.5.6',
        '12345.1.1',
        '1.1234567.1',
        '',
        'a.b.c',
        '26.3.0\n',
        ' 26.3.0',
        '26.3.0-beta',
        '26..0',
        '٢٦.٣.٠'
      ]) {
        c.buildPattern(value)
      }
      return Promise.resolve()
    }
  }
]

// ---------------------------------------------------------------------------------------------
// The DRM runner clone, and the cases over it
// ---------------------------------------------------------------------------------------------

interface Expect {
  crossoverBuild: string
  cleanNtdllSha256: string
  patchedNtdllSha256: string
  cxRoot: string
  componentId: string
  lsteamclientDll: string
  lsteamclientSo: string
}

/** The tree and marker both worlds share. */
interface Tree {
  /** Where the marker is written (HOME-relative); the verify always reads `runner`'s. */
  runner: string
  files: Record<string, string>
  modes: Record<string, number>
  links: Record<string, string>
  mtimes: Record<string, number>
  dirs: string[]
  /** The marker as an object, its raw text, or `null` for none. */
  marker: Record<string, unknown> | string | null
  /** The codesign dumps the verify asks for, in order. */
  dumps: RunToolResult[]
}

/** A DRM runner clone, the installed CrossOver it was cloned from and the component its builtins came from. */
interface DrmWorld extends Tree {
  /** What the verify is told to expect (HOME-relative paths). */
  expect: Expect
}

type OverlayWorld = Tree

const DRM_CX = `${DRM_RUNNER}/CrossOver`
const DRM_LOADER = `${DRM_CX}/lib/wine/x86_64-unix/wine`
const DRM_NTDLL = `${DRM_CX}/lib/wine/x86_64-windows/ntdll.dll`
const DRM_DLL = `${DRM_CX}/lib/wine/x86_64-windows/lsteamclient.dll`
const DRM_SO = `${DRM_CX}/lib/wine/x86_64-unix/lsteamclient.so`

const CLEAN = 'clean ntdll bytes'
const PATCHED = 'patched ntdll bytes'

function drmWorld(): DrmWorld {
  const files: Record<string, string> = {
    [`${CX}/share/wine/wine.inf`]: 'inf',
    [`${DRM_CX}/share/wine/wine.inf`]: 'inf',
    [`${DRM_CX}/CrossOver-Hosted Application/wine`]: 'wine wrapper',
    [`${DRM_CX}/CrossOver-Hosted Application/wineloader`]: 'wineloader bytes',
    [`${DRM_CX}/CrossOver-Hosted Application/wineserver`]: 'wineserver bytes',
    [DRM_NTDLL]: PATCHED,
    [`${DRM_NTDLL}.gamelib-orig`]: CLEAN,
    [DRM_DLL]: 'lsteamclient dll bytes',
    [DRM_SO]: 'lsteamclient so bytes',
    [DRM_LOADER]: 'loader bytes',
    [`${COMPONENT}/lsteamclient.dll`]: 'lsteamclient dll bytes',
    [`${COMPONENT}/lsteamclient.so`]: 'lsteamclient so bytes'
  }
  return {
    runner: DRM_RUNNER,
    files,
    modes: {
      [`${DRM_CX}/CrossOver-Hosted Application/wine`]: 0o755,
      [`${DRM_CX}/CrossOver-Hosted Application/wineloader`]: 0o755,
      [`${DRM_CX}/CrossOver-Hosted Application/wineserver`]: 0o755
    },
    links: { [`${DRM_CX}/bin`]: 'CrossOver-Hosted Application' },
    mtimes: {
      [`${CX}/share/wine/wine.inf`]: WINE_INF_SECONDS,
      [`${DRM_CX}/share/wine/wine.inf`]: WINE_INF_SECONDS
    },
    dirs: [],
    marker: {
      schema: 2,
      crossoverBuild: BUILD,
      cleanNtdllSha256: sha256(CLEAN),
      patchedNtdllSha256: sha256(PATCHED),
      componentId: COMPONENT_ID,
      lsteamclientDllSha256: sha256('lsteamclient dll bytes'),
      lsteamclientSoSha256: sha256('lsteamclient so bytes'),
      loaderSha256: sha256('loader bytes'),
      wineloaderSha256: sha256('wineloader bytes'),
      wineloaderResigned: true,
      cloneMethod: 'cp -c',
      createdAt: '2026-11-29T12:00:00.000Z'
    },
    dumps: [dumpOk(SIX_KEYS), dumpOk(SIX_KEYS)],
    expect: {
      crossoverBuild: BUILD,
      cleanNtdllSha256: sha256(CLEAN),
      patchedNtdllSha256: sha256(PATCHED),
      cxRoot: CX,
      componentId: COMPONENT_ID,
      lsteamclientDll: `${COMPONENT}/lsteamclient.dll`,
      lsteamclientSo: `${COMPONENT}/lsteamclient.so`
    }
  }
}

function seedOf(w: Tree): CloneTreeSeed {
  const files = { ...w.files }
  if (w.marker !== null) {
    files[`${w.runner}/${RUNNER_MARKER_FILE}`] =
      typeof w.marker === 'string'
        ? w.marker
        : JSON.stringify(w.marker, null, 2)
  }
  return {
    files,
    ...(Object.keys(w.modes).length > 0 ? { modes: w.modes } : {}),
    ...(Object.keys(w.links).length > 0 ? { links: w.links } : {}),
    ...(Object.keys(w.mtimes).length > 0 ? { mtimes: w.mtimes } : {}),
    ...(w.dirs.length > 0 ? { dirs: w.dirs } : {})
  }
}

/** A DRM verify case: the base clone, changed by `edit`. */
function drmCase(
  name: string,
  edit: (w: DrmWorld) => void = () => undefined
): CloneCase {
  const w = drmWorld()
  edit(w)
  return {
    id: ID(name),
    seed: seedOf(w),
    run: async (c) => {
      for (const d of w.dumps) c.rig.script(d)
      await c.verifyDrm(w)
    }
  }
}

/** The marker with members changed (an object marker only). */
const withMarker = (w: Tree, change: Record<string, unknown>): void => {
  w.marker = { ...(w.marker as Record<string, unknown>), ...change }
}

/** The marker without one member (an object marker only). */
const dropMarker = (w: Tree, key: string): void => {
  const copy = { ...(w.marker as Record<string, unknown>) }
  delete copy[key]
  w.marker = copy
}

const noDumps = (w: Tree): void => {
  w.dumps = []
}

/** Moves a world's clone from `DRM_RUNNER` to `to` and makes `DRM_RUNNER` a link to it. */
function moveRunnerBehindALink(
  w: DrmWorld,
  to: string,
  linkTarget: string
): void {
  const move = <T>(map: Record<string, T>): void => {
    for (const key of Object.keys(map)) {
      if (key.startsWith(`${DRM_RUNNER}/`)) {
        map[key.replace(DRM_RUNNER, to)] = map[key] as T
        delete map[key]
      }
    }
  }
  move(w.files)
  move(w.modes)
  move(w.links)
  move(w.mtimes)
  w.runner = to
  w.links[DRM_RUNNER] = linkTarget
}

const drmCases: CloneCase[] = [
  drmCase('verify-drm-ready'),
  drmCase('verify-drm-ready-wineloader-not-resigned', (w) => {
    withMarker(w, { wineloaderResigned: false })
    w.dumps = [dumpOk(SIX_KEYS)]
  }),
  drmCase('verify-drm-ready-wineloader-resigned-is-not-true', (w) => {
    withMarker(w, { wineloaderResigned: 'yes' })
    w.dumps = [dumpOk(SIX_KEYS)]
  }),
  drmCase('verify-drm-ntdll-rehash-mismatch', (w) => {
    noDumps(w)
    w.files[DRM_NTDLL] = 'a tampered patched ntdll'
  }),
  drmCase('verify-drm-ntdll-orig-mismatch', (w) => {
    noDumps(w)
    w.files[`${DRM_NTDLL}.gamelib-orig`] = 'a tampered clean ntdll'
  }),
  drmCase('verify-drm-so-differs-from-marker', (w) => {
    noDumps(w)
    w.files[DRM_SO] = 'a tampered so'
  }),
  drmCase('verify-drm-dll-differs-from-marker', (w) => {
    noDumps(w)
    w.files[DRM_DLL] = 'a tampered dll'
  }),
  drmCase('verify-drm-dll-differs-from-the-component', (w) => {
    noDumps(w)
    w.files[`${COMPONENT}/lsteamclient.dll`] = 'a newer component dll'
  }),
  drmCase('verify-drm-so-differs-from-the-component', (w) => {
    noDumps(w)
    w.files[`${COMPONENT}/lsteamclient.so`] = 'a newer component so'
  }),
  drmCase('verify-drm-component-file-unreadable', (w) => {
    noDumps(w)
    delete w.files[`${COMPONENT}/lsteamclient.dll`]
  }),
  drmCase('verify-drm-dll-missing', (w) => {
    noDumps(w)
    delete w.files[DRM_DLL]
  }),
  drmCase('verify-drm-so-is-a-link', (w) => {
    noDumps(w)
    delete w.files[DRM_SO]
    w.files[`${DRM_CX}/lib/wine/x86_64-unix/elsewhere.so`] =
      'lsteamclient so bytes'
    w.links[DRM_SO] = 'elsewhere.so'
  }),
  drmCase('verify-drm-marker-schema-one', (w) => {
    noDumps(w)
    withMarker(w, { schema: 1 })
  }),
  drmCase('verify-drm-marker-schema-is-text', (w) => {
    noDumps(w)
    withMarker(w, { schema: '2' })
  }),
  drmCase('verify-drm-marker-schema-missing', (w) => {
    noDumps(w)
    dropMarker(w, 'schema')
  }),
  drmCase('verify-drm-marker-is-null', (w) => {
    noDumps(w)
    w.marker = 'null'
  }),
  drmCase('verify-drm-marker-is-a-list', (w) => {
    noDumps(w)
    w.marker = '[2]'
  }),
  drmCase('verify-drm-marker-is-not-json', (w) => {
    noDumps(w)
    w.marker = 'not json at all'
  }),
  drmCase('verify-drm-marker-build-differs', (w) => {
    noDumps(w)
    withMarker(w, { crossoverBuild: '26.2.0.1' })
  }),
  drmCase('verify-drm-marker-clean-hash-differs', (w) => {
    noDumps(w)
    withMarker(w, { cleanNtdllSha256: sha256('another clean ntdll') })
  }),
  drmCase('verify-drm-marker-patched-hash-differs', (w) => {
    noDumps(w)
    withMarker(w, { patchedNtdllSha256: sha256('another patched ntdll') })
  }),
  drmCase('verify-drm-marker-component-differs', (w) => {
    noDumps(w)
    withMarker(w, { componentId: 'steamclient-layer-cx26.2.0.1' })
  }),
  drmCase('verify-drm-bin-is-not-a-link', (w) => {
    noDumps(w)
    delete w.links[`${DRM_CX}/bin`]
    w.files[`${DRM_CX}/bin/wine`] = 'wine wrapper'
    w.files[`${DRM_CX}/bin/wineloader`] = 'wineloader bytes'
    w.files[`${DRM_CX}/bin/wineserver`] = 'wineserver bytes'
  }),
  drmCase('verify-drm-bin-link-changed', (w) => {
    noDumps(w)
    w.links[`${DRM_CX}/bin`] = 'Elsewhere'
  }),
  drmCase('verify-drm-wine-is-not-executable', (w) => {
    noDumps(w)
    w.modes[`${DRM_CX}/CrossOver-Hosted Application/wine`] = 0o644
  }),
  drmCase('verify-drm-wineserver-is-not-executable', (w) => {
    noDumps(w)
    w.modes[`${DRM_CX}/CrossOver-Hosted Application/wineserver`] = 0o600
  }),
  drmCase('verify-drm-loader-differs-from-marker', (w) => {
    noDumps(w)
    w.files[DRM_LOADER] = 'a tampered loader'
  }),
  drmCase('verify-drm-wineloader-differs-from-marker', (w) => {
    noDumps(w)
    w.files[`${DRM_CX}/CrossOver-Hosted Application/wineloader`] =
      'a tampered wineloader'
  }),
  drmCase('verify-drm-wineloader-hash-missing-from-marker', (w) => {
    noDumps(w)
    dropMarker(w, 'wineloaderSha256')
  }),
  drmCase('verify-drm-mtime-differs', (w) => {
    noDumps(w)
    w.mtimes[`${DRM_CX}/share/wine/wine.inf`] = WINE_INF_SECONDS + 5
  }),
  drmCase('verify-drm-loader-lacks-dyld', (w) => {
    w.dumps = [dumpOk(STOCK_LOADER_ENTITLEMENTS)]
  }),
  drmCase('verify-drm-loader-lacks-a-stock-key', (w) => {
    w.dumps = [
      dumpOk([...STOCK_LOADER_ENTITLEMENTS.slice(1), DYLD_ENTITLEMENT])
    ]
  }),
  drmCase('verify-drm-loader-has-extra-keys', (w) => {
    w.dumps = [
      dumpOk([...SIX_KEYS, 'com.apple.security.device.microphone']),
      dumpOk(SIX_KEYS)
    ]
  }),
  drmCase('verify-drm-loader-entitlements-unreadable', (w) => {
    w.dumps = [toolReply.failed(1, 'not signed')]
  }),
  drmCase('verify-drm-loader-entitlements-dump-timed-out', (w) => {
    w.dumps = [toolReply.timedOut()]
  }),
  drmCase('verify-drm-loader-dump-is-not-a-plist', (w) => {
    w.dumps = [toolReply.ok('Executable=/some/where\n')]
  }),
  drmCase('verify-drm-wineloader-lacks-dyld', (w) => {
    w.dumps = [dumpOk(SIX_KEYS), dumpOk(STOCK_LOADER_ENTITLEMENTS)]
  }),
  drmCase('verify-drm-wineloader-entitlements-unreadable', (w) => {
    w.dumps = [dumpOk(SIX_KEYS), toolReply.failed(1)]
  }),
  drmCase('verify-drm-runner-dir-is-a-link', (w) => {
    noDumps(w)
    moveRunnerBehindALink(w, `${DRM_RUNNERS}/elsewhere`, 'elsewhere')
  }),
  drmCase('verify-drm-crossover-folder-is-a-file', (w) => {
    noDumps(w)
    for (const key of Object.keys(w.files)) {
      if (key.startsWith(`${DRM_CX}/`)) delete w.files[key]
    }
    w.modes = {}
    w.links = {}
    w.mtimes = { [`${CX}/share/wine/wine.inf`]: WINE_INF_SECONDS }
    w.files[DRM_CX] = 'not a directory'
  }),
  drmCase('verify-drm-ntdll-is-a-link', (w) => {
    noDumps(w)
    delete w.files[DRM_NTDLL]
    w.files[`${DRM_CX}/lib/wine/x86_64-windows/other.dll`] = PATCHED
    w.links[DRM_NTDLL] = 'other.dll'
  }),
  drmCase('verify-drm-no-marker-at-all', (w) => {
    noDumps(w)
    w.marker = null
  })
]

// ---------------------------------------------------------------------------------------------
// The overlay runner clone, and the cases over it
// ---------------------------------------------------------------------------------------------

const OV_CX = `${OVERLAY_RUNNER}/CrossOver`

function overlayWorld(): OverlayWorld {
  return {
    runner: OVERLAY_RUNNER,
    files: {
      [`${CX}/lib/wine/x86_64-unix/wine`]: 'installed wine loader',
      [`${CX}/bin/wineloader`]: 'installed wineloader',
      [`${OV_CX}/lib/wine/x86_64-unix/wine`]: 'signed wine loader',
      [`${OV_CX}/bin/wineloader`]: 'signed wineloader'
    },
    modes: {},
    links: {},
    mtimes: {},
    dirs: [],
    marker: {
      schema: 'overlay-1',
      crossoverBuild: BUILD,
      wineLoaderSha256: sha256('signed wine loader'),
      wineloaderSha256: sha256('signed wineloader'),
      sourceWineLoaderSha256: sha256('installed wine loader'),
      sourceWineloaderSha256: sha256('installed wineloader'),
      cloneMethod: 'cp -c',
      createdAt: '2026-11-29T12:00:00.000Z'
    },
    dumps: [dumpOk(SIX_KEYS), dumpOk(SIX_KEYS)]
  }
}

function overlayCase(
  name: string,
  edit: (w: OverlayWorld) => void = () => undefined
): CloneCase {
  const w = overlayWorld()
  edit(w)
  return {
    id: ID(name),
    seed: seedOf(w),
    run: async (c) => {
      for (const d of w.dumps) c.rig.script(d)
      await c.verifyOverlay()
    }
  }
}

const overlayCases: CloneCase[] = [
  overlayCase('verify-overlay-ready'),
  overlayCase('verify-overlay-ready-with-other-keys', (w) => {
    w.dumps = [
      dumpOk([...SIX_KEYS, 'com.apple.security.device.microphone']),
      dumpOk([DYLD_ENTITLEMENT])
    ]
  }),
  overlayCase('verify-overlay-schema-changed', (w) => {
    noDumps(w)
    withMarker(w, { schema: 'overlay-2' })
  }),
  overlayCase('verify-overlay-schema-is-a-number', (w) => {
    noDumps(w)
    withMarker(w, { schema: 2 })
  }),
  overlayCase('verify-overlay-build-differs', (w) => {
    noDumps(w)
    withMarker(w, { crossoverBuild: '26.2.0.1' })
  }),
  overlayCase('verify-overlay-wine-loader-changed', (w) => {
    noDumps(w)
    w.files[`${OV_CX}/lib/wine/x86_64-unix/wine`] = 'a tampered loader'
  }),
  overlayCase('verify-overlay-wineloader-changed', (w) => {
    w.dumps = [dumpOk(SIX_KEYS)]
    w.files[`${OV_CX}/bin/wineloader`] = 'a tampered wineloader'
  }),
  overlayCase('verify-overlay-installed-wine-loader-differs', (w) => {
    noDumps(w)
    w.files[`${CX}/lib/wine/x86_64-unix/wine`] = 'an updated installed loader'
  }),
  overlayCase('verify-overlay-installed-wineloader-differs', (w) => {
    w.dumps = [dumpOk(SIX_KEYS)]
    w.files[`${CX}/bin/wineloader`] = 'an updated installed wineloader'
  }),
  overlayCase('verify-overlay-wine-loader-lacks-dyld', (w) => {
    w.dumps = [dumpOk(STOCK_LOADER_ENTITLEMENTS)]
  }),
  overlayCase('verify-overlay-wineloader-lacks-dyld', (w) => {
    w.dumps = [dumpOk(SIX_KEYS), dumpOk(STOCK_LOADER_ENTITLEMENTS)]
  }),
  overlayCase('verify-overlay-wine-loader-entitlements-unreadable', (w) => {
    w.dumps = [toolReply.failed(1)]
  }),
  overlayCase('verify-overlay-wineloader-entitlements-unreadable', (w) => {
    w.dumps = [dumpOk(SIX_KEYS), toolReply.timedOut()]
  }),
  overlayCase('verify-overlay-marker-hash-missing', (w) => {
    noDumps(w)
    dropMarker(w, 'wineLoaderSha256')
  }),
  overlayCase('verify-overlay-source-hash-missing', (w) => {
    noDumps(w)
    dropMarker(w, 'sourceWineLoaderSha256')
  }),
  overlayCase('verify-overlay-clone-loader-is-a-link', (w) => {
    noDumps(w)
    delete w.files[`${OV_CX}/lib/wine/x86_64-unix/wine`]
    w.files[`${OV_CX}/lib/wine/x86_64-unix/other`] = 'signed wine loader'
    w.links[`${OV_CX}/lib/wine/x86_64-unix/wine`] = 'other'
  }),
  overlayCase('verify-overlay-marker-is-a-link', (w) => {
    noDumps(w)
    w.marker = null
    w.files[`${OVERLAY_RUNNER}/other.json`] = '{}'
    w.links[`${OVERLAY_RUNNER}/${RUNNER_MARKER_FILE}`] = 'other.json'
  })
]

// ---------------------------------------------------------------------------------------------
// The entitlement dump, the signer, the xattr scrub, in-use and removal
// ---------------------------------------------------------------------------------------------

const PARTIAL = `${DRM_RUNNERS}/.crossover-${BUILD}.partial-AbC123`
const PARTIAL_LOADER = `${PARTIAL}/CrossOver/lib/wine/x86_64-unix/wine`
const PARTIAL_WINELOADER = `${PARTIAL}/CrossOver/bin/wineloader`
const STOCK_LOADER_TEXT = 'stock loader bytes'

const signSeed = (): CloneTreeSeed => ({
  files: { [PARTIAL_LOADER]: STOCK_LOADER_TEXT },
  modes: { [PARTIAL_LOADER]: 0o755 }
})

const dumpCase = (name: string, replies: RunToolResult[]): CloneCase => ({
  id: ID(name),
  seed: {},
  run: async (c) => {
    for (const reply of replies) {
      c.rig.script(reply)
      await c.dump(`${CX}/lib/wine/x86_64-unix/wine`)
    }
  }
})

const KEY_A = 'com.apple.security.cs.allow-jit'

const dumpCases: CloneCase[] = [
  dumpCase('dump-stock-keys', [dumpOk(STOCK_LOADER_ENTITLEMENTS)]),
  dumpCase('dump-six-keys', [dumpOk(SIX_KEYS)]),
  dumpCase('dump-an-empty-dict', [toolReply.ok(dumpXml([]))]),
  dumpCase('dump-keeps-the-order-of-the-dump', [
    dumpOk([DYLD_ENTITLEMENT, ...STOCK_LOADER_ENTITLEMENTS].reverse())
  ]),
  dumpCase('dump-a-key-that-is-false', [
    toolReply.ok(dumpXml([], `\t<key>${KEY_A}</key>\n\t<false/>\n`))
  ]),
  dumpCase('dump-a-key-with-a-string-value', [
    toolReply.ok(
      dumpXml(
        STOCK_LOADER_ENTITLEMENTS,
        `\t<key>${KEY_A}</key>\n\t<string>yes</string>\n`
      )
    )
  ]),
  dumpCase('dump-a-nested-dict', [
    toolReply.ok(
      dumpXml(
        STOCK_LOADER_ENTITLEMENTS,
        `\t<key>nested</key>\n\t<dict>\n\t\t<key>${KEY_A}</key>\n\t\t<true/>\n\t</dict>\n`
      )
    )
  ]),
  dumpCase('dump-an-array-value', [
    toolReply.ok(dumpXml([], `\t<key>list</key>\n\t<array>\n\t</array>\n`))
  ]),
  dumpCase('dump-a-bare-true', [
    toolReply.ok('<plist version="1.0"><dict><true/></dict></plist>')
  ]),
  dumpCase('dump-without-a-dict', [
    toolReply.ok('<?xml version="1.0"?><plist version="1.0"></plist>')
  ]),
  dumpCase('dump-with-the-close-before-the-open', [
    toolReply.ok('<plist></dict><dict>')
  ]),
  dumpCase('dump-with-no-plist-at-all', [toolReply.ok('Executable=/x\n')]),
  dumpCase('dump-with-text-before-the-xml', [
    toolReply.ok(`Executable=/x\n${dumpXml(SIX_KEYS)}`)
  ]),
  dumpCase('dump-from-a-plist-element-alone', [
    toolReply.ok(
      `<plist version="1.0"><dict><key>${KEY_A}</key><true/></dict></plist>`
    )
  ]),
  dumpCase('dump-with-blank-space-between-key-and-true', [
    toolReply.ok(
      `<plist><dict><key>${KEY_A}</key>\n\n   \t<true/></dict></plist>`
    )
  ]),
  dumpCase('dump-with-no-space-between-key-and-true', [
    toolReply.ok(`<plist><dict><key>${KEY_A}</key><true/></dict></plist>`)
  ]),
  dumpCase('dump-with-space-between-pairs-only', [
    toolReply.ok(
      `<plist><dict>  <key>${KEY_A}</key><true/>   <key>b</key><true/>  </dict></plist>`
    )
  ]),
  dumpCase('dump-an-empty-key', [
    toolReply.ok('<plist><dict><key></key><true/></dict></plist>')
  ]),
  dumpCase('dump-a-key-of-two-hundred', [
    toolReply.ok(
      `<plist><dict><key>${'k'.repeat(200)}</key><true/></dict></plist>`
    )
  ]),
  dumpCase('dump-a-key-of-two-hundred-and-one', [
    toolReply.ok(
      `<plist><dict><key>${'k'.repeat(201)}</key><true/></dict></plist>`
    )
  ]),
  dumpCase('dump-two-dicts-take-the-outer-span', [
    toolReply.ok(
      `<plist><dict><key>a</key><true/></dict><dict><key>b</key><true/></dict></plist>`
    )
  ]),
  dumpCase('dump-fails-with-an-exit-code', [toolReply.failed(1, 'no')]),
  dumpCase('dump-times-out', [toolReply.timedOut()]),
  dumpCase('dump-is-cancelled', [toolReply.aborted()]),
  dumpCase('dump-exit-null-with-output', [{ ...dumpOk(SIX_KEYS), code: null }])
]

/** A resign case: the stock loader in a partial dir, the replies the signer asks for. */
function resignCase(
  name: string,
  mode: 'strict' | 'derived',
  replies: (c: Ctx) => Reply[]
): CloneCase {
  return {
    id: ID(name),
    seed: signSeed(),
    run: async (c) => {
      for (const reply of replies(c)) c.rig.script(reply)
      await c.resign(PARTIAL_LOADER, PARTIAL, mode)
    }
  }
}

const OK_SIGN = toolReply.ok()

const resignCases: CloneCase[] = [
  resignCase('resign-strict-stock-keys', 'strict', (c) => [
    dumpOk(STOCK_LOADER_ENTITLEMENTS),
    c.signReply(OK_SIGN),
    dumpOk(SIX_KEYS)
  ]),
  resignCase('resign-strict-already-six-keys', 'strict', (c) => [
    dumpOk(SIX_KEYS),
    c.signReply(OK_SIGN),
    dumpOk(SIX_KEYS)
  ]),
  resignCase('resign-strict-keys-in-any-order', 'strict', (c) => [
    dumpOk([...STOCK_LOADER_ENTITLEMENTS].reverse()),
    c.signReply(OK_SIGN),
    dumpOk(SIX_KEYS)
  ]),
  resignCase('resign-strict-refuses-a-seventh-key', 'strict', () => [
    dumpOk([...STOCK_LOADER_ENTITLEMENTS, KEY_A])
  ]),
  resignCase('resign-strict-refuses-a-missing-stock-key', 'strict', () => [
    dumpOk(STOCK_LOADER_ENTITLEMENTS.slice(1))
  ]),
  resignCase('resign-strict-refuses-an-empty-dump', 'strict', () => [
    toolReply.ok(dumpXml([]))
  ]),
  resignCase('resign-strict-refuses-a-duplicated-key', 'strict', () => [
    dumpOk([...STOCK_LOADER_ENTITLEMENTS, STOCK_LOADER_ENTITLEMENTS[0] ?? ''])
  ]),
  resignCase('resign-strict-unreadable-dump', 'strict', () => [
    toolReply.failed(1, 'code object is not signed at all')
  ]),
  resignCase('resign-strict-dump-with-a-non-true-value', 'strict', () => [
    toolReply.ok(
      dumpXml(STOCK_LOADER_ENTITLEMENTS, `\t<key>${KEY_A}</key>\n\t<false/>\n`)
    )
  ]),
  resignCase('resign-derived-keeps-every-key', 'derived', (c) => [
    dumpOk([...STOCK_LOADER_ENTITLEMENTS, KEY_A]),
    c.signReply(OK_SIGN),
    dumpOk([...SIX_KEYS, KEY_A])
  ]),
  resignCase('resign-derived-adds-dyld-to-an-empty-set', 'derived', (c) => [
    toolReply.ok(dumpXml([])),
    c.signReply(OK_SIGN),
    dumpOk([DYLD_ENTITLEMENT])
  ]),
  resignCase('resign-derived-keeps-dyld-once', 'derived', (c) => [
    dumpOk([DYLD_ENTITLEMENT, KEY_A]),
    c.signReply(OK_SIGN),
    dumpOk([DYLD_ENTITLEMENT, KEY_A])
  ]),
  resignCase('resign-derived-sorts-by-code-unit', 'derived', (c) => [
    dumpOk(['b.key', 'B.key', 'a.key', DYLD_ENTITLEMENT]),
    c.signReply(OK_SIGN),
    dumpOk(['b.key', 'B.key', 'a.key', DYLD_ENTITLEMENT])
  ]),
  resignCase('resign-sign-fails', 'strict', (c) => [
    dumpOk(STOCK_LOADER_ENTITLEMENTS),
    c.signReply(toolReply.failed(1, 'signing failed: the identity was refused'))
  ]),
  resignCase('resign-sign-fails-with-a-long-message', 'strict', (c) => [
    dumpOk(STOCK_LOADER_ENTITLEMENTS),
    c.signReply(toolReply.failed(2, `${'x'.repeat(79)}éz and more after it`))
  ]),
  resignCase('resign-sign-times-out', 'strict', (c) => [
    dumpOk(STOCK_LOADER_ENTITLEMENTS),
    c.signReply(toolReply.timedOut())
  ]),
  resignCase('resign-lacks-dyld-after-signing', 'strict', (c) => [
    dumpOk(STOCK_LOADER_ENTITLEMENTS),
    c.signReply(OK_SIGN),
    dumpOk(STOCK_LOADER_ENTITLEMENTS)
  ]),
  resignCase('resign-unreadable-after-signing', 'strict', (c) => [
    dumpOk(STOCK_LOADER_ENTITLEMENTS),
    c.signReply(OK_SIGN),
    toolReply.failed(1)
  ]),
  resignCase('resign-derived-lacks-a-key-after-signing', 'derived', (c) => [
    dumpOk([...STOCK_LOADER_ENTITLEMENTS, KEY_A]),
    c.signReply(OK_SIGN),
    dumpOk(SIX_KEYS)
  ]),
  {
    id: ID('resign-twice-numbers-the-plists'),
    seed: {
      files: {
        [PARTIAL_LOADER]: STOCK_LOADER_TEXT,
        [PARTIAL_WINELOADER]: 'stock wineloader bytes'
      },
      modes: { [PARTIAL_LOADER]: 0o755, [PARTIAL_WINELOADER]: 0o755 }
    },
    run: async (c) => {
      for (const loader of [PARTIAL_LOADER, PARTIAL_WINELOADER]) {
        for (const reply of [
          dumpOk(STOCK_LOADER_ENTITLEMENTS),
          c.signReply(OK_SIGN),
          dumpOk(SIX_KEYS)
        ]) {
          c.rig.script(reply)
        }
        await c.resign(loader, PARTIAL, 'strict')
      }
    }
  },
  {
    id: ID('resign-the-stock-copy-already-exists'),
    seed: {
      files: {
        [PARTIAL_LOADER]: STOCK_LOADER_TEXT,
        [`${PARTIAL_LOADER}.gamelib-orig`]: 'an earlier stock copy'
      },
      modes: { [PARTIAL_LOADER]: 0o755 }
    },
    run: async (c) => {
      await c.resign(PARTIAL_LOADER, PARTIAL, 'strict')
    }
  }
]

const XATTR_DEST = `${PARTIAL}/CrossOver`
const SCRUB_FILES = [
  'lib/wine/x86_64-unix/wine',
  'lib/wine/x86_64-windows/ntdll.dll',
  'lib/wine/x86_64-unix/lsteamclient.so',
  'lib/wine/x86_64-windows/lsteamclient.dll',
  'bin/wineloader'
]

function scrubCase(name: string, replies: RunToolResult[]): CloneCase {
  return {
    id: ID(name),
    seed: {},
    run: async (c) => {
      for (const reply of replies) c.rig.script(reply)
      await c.scrub(XATTR_DEST)
    }
  }
}

const noAttrs = (): RunToolResult[] => SCRUB_FILES.map(() => toolReply.ok(''))

const scrubCases: CloneCase[] = [
  scrubCase('scrub-clean', [toolReply.ok(), toolReply.ok(), ...noAttrs()]),
  scrubCase('scrub-provenance-remains', [
    toolReply.ok(),
    toolReply.ok(),
    toolReply.ok(''),
    toolReply.ok('com.apple.provenance\n'),
    toolReply.ok(''),
    toolReply.ok(''),
    toolReply.ok('')
  ]),
  scrubCase('scrub-quarantine-remains', [
    toolReply.ok(),
    toolReply.ok(),
    toolReply.ok(''),
    toolReply.ok(''),
    toolReply.ok('  com.apple.quarantine  \ncom.apple.provenance\n')
  ]),
  scrubCase('scrub-an-attribute-that-only-contains-the-name', [
    toolReply.ok(),
    toolReply.ok(),
    toolReply.ok('com.apple.quarantine.extra\n'),
    ...noAttrs().slice(1)
  ]),
  scrubCase('scrub-delete-fails-but-does-not-time-out', [
    toolReply.failed(1, 'No such xattr'),
    toolReply.failed(1, 'No such xattr'),
    ...noAttrs()
  ]),
  scrubCase('scrub-quarantine-delete-times-out', [toolReply.timedOut()]),
  scrubCase('scrub-provenance-delete-is-cancelled', [
    toolReply.ok(),
    toolReply.aborted()
  ]),
  scrubCase('scrub-reads-the-stdout-of-a-failed-listing', [
    toolReply.ok(),
    toolReply.ok(),
    toolReply.failed(1, 'No such file', 'com.apple.quarantine\n')
  ])
]

const psWith = (...lines: string[]): RunToolResult =>
  toolReply.ok(lines.join('\n') + '\n')

const inUseCase = (
  name: string,
  reply: (home: string) => RunToolResult
): CloneCase => ({
  id: ID(name),
  seed: {},
  run: async (c) => {
    c.rig.script(reply(c.home))
    await c.inUse(DRM_RUNNER)
  }
})

const inUseCases: CloneCase[] = [
  inUseCase('in-use-a-process-runs-from-the-runner', (home) =>
    psWith(
      '/sbin/launchd',
      `${join(home, DRM_RUNNER)}/CrossOver/bin/wineserver --foreground`
    )
  ),
  inUseCase('in-use-a-sibling-with-the-same-prefix-is-not', (home) =>
    psWith(`${join(home, DRM_RUNNER)}-old/CrossOver/bin/wine`)
  ),
  inUseCase('in-use-nothing-matches', () =>
    psWith('/sbin/launchd', '/usr/bin/ps')
  ),
  inUseCase('in-use-ps-fails-counts-as-in-use', () => toolReply.failed(1)),
  inUseCase('in-use-ps-times-out-counts-as-in-use', () => toolReply.timedOut()),
  inUseCase('in-use-ps-is-cancelled-counts-as-in-use', () =>
    toolReply.aborted()
  ),
  inUseCase('in-use-an-empty-listing-is-not', () => toolReply.ok(''))
]

const RUNNERS_TREE: Record<string, string> = {
  [`${DRM_RUNNERS}/crossover-${BUILD}/CrossOver/bin/wine`]: 'wine',
  [`${DRM_RUNNERS}/crossover-${BUILD}/gamelib-runner.json`]: '{}',
  [`${DRM_RUNNERS}/crossover-25.1.0.1/CrossOver/bin/wine`]: 'old wine',
  [`${DRM_RUNNERS}/.crossover-${BUILD}.partial-AbC123/CrossOver/x`]: 'partial',
  [`${DRM_RUNNERS}/notes/readme.txt`]: 'not a runner',
  [`${DRM_RUNNERS}/crossover-${BUILD}.bak/file`]: 'a backup',
  [`${APPF}/steam-bridge/drm/valve-client/1/steamclient64.dll`]: 'valve'
}

const PARTIAL_DIR = `${DRM_RUNNERS}/.crossover-${BUILD}.partial-AbC123`

/** A removal case over the runners tree. `target` keeps any `..` it holds: it is joined as text, never normalised. */
const removeCase = (
  name: string,
  target: string,
  opts: { root?: string; links?: Record<string, string>; inside?: boolean } = {}
): CloneCase => ({
  id: ID(name),
  seed: {
    files: RUNNERS_TREE,
    ...(opts.links ? { links: opts.links } : {})
  },
  run: async (c) => {
    if (opts.inside) await c.removeInside(opts.root ?? DRM_RUNNERS, target)
    else await c.safeRemove(opts.root ?? DRM_RUNNERS, target)
  }
})

const removeCases: CloneCase[] = [
  removeCase('safe-remove-a-runner', `${DRM_RUNNERS}/crossover-${BUILD}`),
  removeCase('safe-remove-an-old-runner', `${DRM_RUNNERS}/crossover-25.1.0.1`),
  removeCase('safe-remove-a-partial', PARTIAL_DIR),
  removeCase('safe-remove-refuses-the-root', DRM_RUNNERS),
  removeCase(
    'safe-remove-refuses-a-grandchild',
    `${DRM_RUNNERS}/crossover-${BUILD}/CrossOver`
  ),
  removeCase(
    'safe-remove-refuses-a-name-that-is-not-a-runner',
    `${DRM_RUNNERS}/notes`
  ),
  removeCase(
    'safe-remove-refuses-a-lookalike-name',
    `${DRM_RUNNERS}/crossover-${BUILD}.bak`
  ),
  removeCase(
    'safe-remove-refuses-a-sibling-root',
    `${APPF}/steam-bridge/drm/valve-client`
  ),
  removeCase(
    'safe-remove-refuses-a-path-outside-the-root',
    `${APPF}/steam-bridge/drm/crossover-${BUILD}`
  ),
  removeCase(
    'safe-remove-refuses-a-dot-dot-escape',
    `${DRM_RUNNERS}/../valve-client`
  ),
  removeCase('safe-remove-a-missing-runner', `${DRM_RUNNERS}/crossover-9.9.9`),
  removeCase('safe-remove-refuses-a-link', `${DRM_RUNNERS}/crossover-3.0.0`, {
    links: { [`${DRM_RUNNERS}/crossover-3.0.0`]: 'crossover-25.1.0.1' }
  }),
  removeCase('remove-inside-a-partial-file', `${PARTIAL_DIR}/CrossOver/x`, {
    root: PARTIAL_DIR,
    inside: true
  }),
  removeCase('remove-inside-a-partial-folder', `${PARTIAL_DIR}/CrossOver`, {
    root: PARTIAL_DIR,
    inside: true
  }),
  removeCase('remove-inside-refuses-the-root-itself', PARTIAL_DIR, {
    root: PARTIAL_DIR,
    inside: true
  }),
  removeCase(
    'remove-inside-refuses-a-sibling',
    `${DRM_RUNNERS}/crossover-25.1.0.1`,
    { root: PARTIAL_DIR, inside: true }
  ),
  removeCase(
    'remove-inside-a-missing-path-is-quiet',
    `${PARTIAL_DIR}/nothing`,
    { root: PARTIAL_DIR, inside: true }
  )
]

// ---------------------------------------------------------------------------------------------
// The DRM runner's settings
// ---------------------------------------------------------------------------------------------

interface RunnerSettingsInput {
  appId: string
  kind: BridgeRunnerKind
  runner: DrmBridgeRunner
  global: Record<string, unknown>
  crossoverWine: WineInstallation | null
}

/** A runner as `readyFor` builds it, under `kind`'s root in `home`. */
function runnerOf(
  home: string,
  kind: BridgeRunnerKind,
  build = BUILD
): DrmBridgeRunner {
  const root = join(
    home,
    APPF,
    'steam-bridge',
    kind,
    'runners',
    `crossover-${build}`
  )
  const ready = readyFor(join(root, 'CrossOver'), root, build, {})
  return {
    crossoverBuild: ready.crossoverBuild,
    runnerDir: ready.runnerDir,
    cxRoot: ready.cxRoot,
    wrapperBin: ready.wrapperBin,
    wineloaderBin: ready.wineloaderBin,
    wineserverBin: ready.wineserverBin,
    windowsDllDir: ready.windowsDllDir,
    unixDllDir: ready.unixDllDir
  }
}

/** The runner of `build` rooted at `root` (a runner directory), every member consistent with it. */
const runnerAt = (root: string, build: string): DrmBridgeRunner => ({
  crossoverBuild: build,
  runnerDir: root,
  cxRoot: `${root}/CrossOver`,
  wrapperBin: `${root}/CrossOver/bin/wine`,
  wineloaderBin: `${root}/CrossOver/bin/wineloader`,
  wineserverBin: `${root}/CrossOver/bin/wineserver`,
  windowsDllDir: `${root}/CrossOver/lib/wine/x86_64-windows`,
  unixDllDir: `${root}/CrossOver/lib/wine/x86_64-unix`
})

const GLOBAL_SETTINGS: Record<string, unknown> = {
  wineVersion: {
    bin: '/g/wine',
    name: 'Global',
    type: 'wine',
    wineserver: '/g/wineserver'
  },
  winePrefix: '/prefix/global',
  wineCrossoverBottle: '',
  enviromentOptions: [{ key: 'K', value: 'v' }],
  nvidiaPrime: false,
  showFps: false
}

const CROSSOVER_WINE: WineInstallation = {
  bin: '/cx/bin/wine',
  name: 'CrossOver (bridge bottle runtime)',
  type: 'crossover',
  wineserver: '/cx/bin/wineserver'
}

type RunnerEdit = (runner: DrmBridgeRunner) => DrmBridgeRunner

/** The two cases of one runner: the installation it earns and the settings built from it. */
const runnerCase = (
  name: string,
  opts: {
    kind?: BridgeRunnerKind
    runnerKind?: BridgeRunnerKind
    edit?: RunnerEdit
    settings?: Partial<RunnerSettingsInput>
    only?: 'installation' | 'settings'
  } = {}
): CloneCase[] => {
  const kind = opts.kind ?? 'drm'
  const make = (c: Ctx): DrmBridgeRunner => {
    const base = runnerOf(c.home, opts.runnerKind ?? kind)
    return opts.edit ? opts.edit(base) : base
  }
  const cases: CloneCase[] = []
  if (opts.only !== 'settings') {
    cases.push({
      id: ID(`runner-installation-${name}`),
      seed: {},
      run: (c) => {
        c.runnerInstallation(make(c), kind)
        return Promise.resolve()
      }
    })
  }
  if (opts.only !== 'installation') {
    cases.push({
      id: ID(`runner-settings-${name}`),
      seed: {},
      run: (c) => {
        c.runnerSettings({
          appId: '219990',
          kind,
          runner: make(c),
          global: GLOBAL_SETTINGS,
          crossoverWine: CROSSOVER_WINE,
          ...opts.settings
        })
        return Promise.resolve()
      }
    })
  }
  return cases
}

const set =
  (change: Partial<DrmBridgeRunner>): RunnerEdit =>
  (runner) => ({ ...runner, ...change })

const runnerCases: CloneCase[] = [
  ...runnerCase('drm'),
  ...runnerCase('overlay', { kind: 'overlay' }),
  ...runnerCase('overlay-runner-as-drm', {
    kind: 'drm',
    runnerKind: 'overlay'
  }),
  ...runnerCase('drm-runner-as-overlay', {
    kind: 'overlay',
    runnerKind: 'drm'
  }),
  ...runnerCase('other-build', {
    edit: (r) =>
      runnerAt(
        r.runnerDir.replace(`crossover-${BUILD}`, 'crossover-27.1.0.5'),
        '27.1.0.5'
      )
  }),
  ...runnerCase('build-field-differs', {
    edit: set({ crossoverBuild: '26.2.0.1' })
  }),
  ...runnerCase('five-part-build', {
    edit: (r) =>
      runnerAt(
        r.runnerDir.replace(`crossover-${BUILD}`, 'crossover-26.3.0.39832.1'),
        '26.3.0.39832.1'
      )
  }),
  ...runnerCase('relative-cxroot', {
    edit: set({
      cxRoot: 'steam-bridge/drm/runners/crossover-26.3.0.39832/CrossOver'
    })
  }),
  ...runnerCase('cxroot-outside-the-layout', {
    edit: set({ cxRoot: '/opt/CrossOver' })
  }),
  ...runnerCase('runner-dir-differs', {
    edit: (r) => ({ ...r, runnerDir: `${r.runnerDir}x` })
  }),
  ...runnerCase('wrapper-differs', {
    edit: (r) => ({ ...r, wrapperBin: `${r.cxRoot}/bin/wine64` })
  }),
  ...runnerCase('wineloader-differs', {
    edit: (r) => ({ ...r, wineloaderBin: `${r.cxRoot}/bin/other` })
  }),
  ...runnerCase('wineserver-differs', {
    edit: (r) => ({ ...r, wineserverBin: `${r.cxRoot}/bin/other` })
  }),
  ...runnerCase('windows-dll-dir-differs', {
    edit: (r) => ({ ...r, windowsDllDir: `${r.cxRoot}/lib/wine` })
  }),
  ...runnerCase('unix-dll-dir-differs', {
    edit: (r) => ({ ...r, unixDllDir: `${r.cxRoot}/lib/wine/x86_64-windows` })
  }),
  ...runnerCase('empty-field', { edit: set({ wrapperBin: '' }) }),
  ...runnerCase('control-character', {
    edit: (r) => ({ ...r, wineserverBin: `${r.wineserverBin}\n` })
  }),
  ...runnerCase('delete-character', {
    edit: (r) => ({ ...r, unixDllDir: `${r.unixDllDir}\u007f` })
  }),
  ...runnerCase('trailing-slash-on-the-cxroot', {
    edit: (r) => ({ ...r, cxRoot: `${r.cxRoot}/` })
  }),
  ...runnerCase('layout-deeper-in-the-path', {
    edit: () =>
      runnerAt(`/x/steam-bridge/drm/runners/crossover-${BUILD}`, BUILD)
  }),
  ...runnerCase('bad-app-id', { settings: { appId: 'abc' }, only: 'settings' }),
  ...runnerCase('app-id-too-long', {
    settings: { appId: '12345678901' },
    only: 'settings'
  }),
  ...runnerCase('crossover-wine-absent', {
    settings: { crossoverWine: null },
    only: 'settings'
  }),
  ...runnerCase('global-without-an-environment', {
    settings: { global: { ...GLOBAL_SETTINGS, enviromentOptions: undefined } },
    only: 'settings'
  })
]

// ---------------------------------------------------------------------------------------------
// The runner build (97.1-05): `ensureRunnerClone` and `ensureOverlayRunnerClone`
// ---------------------------------------------------------------------------------------------

/** What the stand-in ntdll patch answers. */
type PatchAnswer =
  | { status: 'patched'; text: string }
  | { status: 'refused'; reason: string }

interface EnsureOpts {
  policy: 'drm' | 'overlay'
  /** Used as written, for an app folder that is not an absolute path; the HOME-relative `APPF` otherwise. */
  rawAppFolder?: string
  build?: string
  cleanNtdllSha256?: string
  patch?: PatchAnswer
  /** The names `mkdtemp` hands out for the partial directory, in order. */
  suffixes?: string[]
}

type SeedTree = CloneTreeSeed

const merge = (...seeds: SeedTree[]): SeedTree => ({
  files: Object.assign({}, ...seeds.map((s) => s.files ?? {})),
  modes: Object.assign({}, ...seeds.map((s) => s.modes ?? {})),
  links: Object.assign({}, ...seeds.map((s) => s.links ?? {})),
  mtimes: Object.assign({}, ...seeds.map((s) => s.mtimes ?? {})),
  dirs: seeds.flatMap((s) => s.dirs ?? [])
})

/** The seed without the file at `path`. */
const without = (seed: SeedTree, path: string): SeedTree => {
  const files = { ...seed.files }
  delete files[path]
  return { ...seed, files }
}

const HOSTED = `${CX}/CrossOver-Hosted Application`

/** The installed CrossOver (and, for the DRM policy, its ntdll and the component) a build clones from. */
const installedSeed = (policy: 'drm' | 'overlay'): SeedTree => ({
  files: {
    [`${CX}/share/wine/wine.inf`]: 'inf',
    [`${HOSTED}/wine`]: 'wine wrapper',
    [`${HOSTED}/wineloader`]: 'wineloader bytes',
    [`${HOSTED}/wineserver`]: 'wineserver bytes',
    [`${CX}/lib/wine/x86_64-unix/wine`]: 'loader bytes',
    ...(policy === 'drm'
      ? {
          [NTDLL_FILE]: CLEAN,
          [`${COMPONENT}/lsteamclient.dll`]: 'lsteamclient dll bytes',
          [`${COMPONENT}/lsteamclient.so`]: 'lsteamclient so bytes',
          [`${COMPONENT}/detour-cx${BUILD}.bin`]: 'detour payload bytes'
        }
      : {})
  },
  modes: {
    [`${HOSTED}/wine`]: 0o755,
    [`${HOSTED}/wineloader`]: 0o755,
    [`${HOSTED}/wineserver`]: 0o755,
    [`${CX}/lib/wine/x86_64-unix/wine`]: 0o755
  },
  links: { [`${CX}/bin`]: 'CrossOver-Hosted Application' },
  mtimes: { [`${CX}/share/wine/wine.inf`]: WINE_INF_SECONDS },
  // GameLib's app folder exists before a build runs (the profile makes it), so a build that stops early leaves it.
  dirs: [APPF]
})

const STOCK5 = [...STOCK_LOADER_ENTITLEMENTS]
const SO_UNSIGNED = toolReply.failed(
  1,
  'lsteamclient.so: code object is not signed at all'
)
const NOT_IN_USE = toolReply.ok('')

/** One loader re-sign: the dump, the sign, the dump. */
const resignOk = (
  keys: readonly string[] = STOCK5,
  after: readonly string[] = SIX_KEYS
): Reply[] => [dumpOk(keys), toolReply.ok(), dumpOk(after)]

const scrubOk = (): Reply[] => [toolReply.ok(), toolReply.ok(), ...noAttrs()]

/** Every tool run of a DRM clone, from its `cp` to the scrub. */
const drmBuild = (cp: Reply = cpReply()): Reply[] => [
  cp,
  toolReply.ok(),
  SO_UNSIGNED,
  ...resignOk(),
  ...resignOk(),
  ...scrubOk()
]

/** Every tool run of an overlay clone, from its `cp` to the scrub. */
const overlayBuild = (cp: Reply = cpReply()): Reply[] => [
  cp,
  ...resignOk(),
  ...resignOk(),
  ...scrubOk()
]

/** The verify of a fresh runner: the loader's dump, then `bin/wineloader`'s. */
const bothDumps = (): Reply[] => [dumpOk(SIX_KEYS), dumpOk(SIX_KEYS)]

/** A process listing that shows a process running from each of `dirs` (HOME-relative runner directories). */
const listing = (c: Ctx, ...dirs: string[]): RunToolResult =>
  toolReply.ok(
    [
      '/sbin/launchd',
      ...dirs.map((d) => `${join(c.home, d)}/CrossOver/bin/wineserver`)
    ].join('\n') + '\n'
  )

const ensureCase = (
  name: string,
  opts: EnsureOpts,
  seed: SeedTree,
  script: (c: Ctx) => Reply[]
): CloneCase => ({
  id: ID(name),
  seed,
  run: async (c) => {
    for (const reply of script(c)) c.rig.script(reply)
    await c.ensure(opts)
  }
})

const DRM_OPTS: EnsureOpts = { policy: 'drm' }
const OVERLAY_OPTS: EnsureOpts = { policy: 'overlay' }
const DRM_SEED = installedSeed('drm')
const OVERLAY_SEED = installedSeed('overlay')

/** A stale runner, a running one, two stale partials and an unrelated name beside the current runner. */
const staleTree = (runners: string): SeedTree => ({
  files: {
    [`${runners}/crossover-25.1.0.1/CrossOver/bin/wine`]: 'old wine',
    [`${runners}/crossover-24.0.0.1/CrossOver/bin/wine`]: 'running wine',
    [`${runners}/.crossover-25.1.0.1.partial-Old999/CrossOver/x`]: 'partial',
    [`${runners}/.crossover-${BUILD}.partial-Left11/CrossOver/x`]: 'leftover',
    [`${runners}/notes/readme.txt`]: 'not a runner'
  }
})

/** A runner directory a verify refuses at once: a marker of another schema. */
const brokenRunner = (runner: string, schema: unknown): SeedTree => ({
  files: {
    [`${runner}/gamelib-runner.json`]: JSON.stringify({ schema }, null, 2),
    [`${runner}/CrossOver/share/wine/wine.inf`]: 'inf'
  }
})

/** A runner that verifies, and the dumps its verify asks for. */
const cachedDrm = (): { seed: SeedTree; dumps: Reply[] } => {
  const w = drmWorld()
  return { seed: seedOf(w), dumps: w.dumps }
}
const cachedOverlay = (): { seed: SeedTree; dumps: Reply[] } => {
  const w = overlayWorld()
  return { seed: seedOf(w), dumps: w.dumps }
}
const WORLD_DRM = cachedDrm()
const WORLD_OVERLAY = cachedOverlay()

const buildDrmCases: CloneCase[] = [
  ensureCase('build-drm-fresh', DRM_OPTS, DRM_SEED, () => [
    ...drmBuild(),
    ...bothDumps()
  ]),
  ensureCase(
    'build-drm-fresh-prunes-the-stale-and-keeps-the-running',
    DRM_OPTS,
    merge(DRM_SEED, staleTree(DRM_RUNNERS)),
    (c) => [
      ...drmBuild(),
      ...bothDumps(),
      listing(c, `${DRM_RUNNERS}/crossover-24.0.0.1`)
    ]
  ),
  ensureCase(
    'build-drm-fresh-keeps-everything-when-ps-fails',
    DRM_OPTS,
    merge(DRM_SEED, staleTree(DRM_RUNNERS)),
    () => [...drmBuild(), ...bothDumps(), toolReply.failed(1, 'ps failed')]
  ),
  ensureCase(
    'build-drm-cached',
    DRM_OPTS,
    WORLD_DRM.seed,
    () => WORLD_DRM.dumps
  ),
  ensureCase(
    'build-drm-cached-prunes-the-stale',
    DRM_OPTS,
    merge(WORLD_DRM.seed, staleTree(DRM_RUNNERS)),
    (c) => [...WORLD_DRM.dumps, listing(c, `${DRM_RUNNERS}/crossover-24.0.0.1`)]
  ),
  ensureCase(
    'build-drm-cached-prunes-nothing-when-ps-times-out',
    DRM_OPTS,
    merge(WORLD_DRM.seed, staleTree(DRM_RUNNERS)),
    () => [...WORLD_DRM.dumps, toolReply.timedOut()]
  ),
  ensureCase(
    'build-drm-refused-runner-is-removed-and-rebuilt',
    DRM_OPTS,
    merge(DRM_SEED, brokenRunner(DRM_RUNNER, 1)),
    () => [NOT_IN_USE, ...drmBuild(), ...bothDumps()]
  ),
  ensureCase(
    'build-drm-refused-runner-in-use-is-not-replaced',
    DRM_OPTS,
    merge(DRM_SEED, brokenRunner(DRM_RUNNER, 1)),
    (c) => [listing(c, DRM_RUNNER)]
  ),
  ensureCase(
    'build-drm-refused-runner-with-ps-failing-counts-as-in-use',
    DRM_OPTS,
    merge(DRM_SEED, brokenRunner(DRM_RUNNER, 'two')),
    () => [toolReply.failed(1, 'ps failed')]
  ),
  ensureCase(
    'build-drm-runner-directory-that-is-a-link-is-not-removed',
    DRM_OPTS,
    merge(DRM_SEED, {
      files: { [`${DRM_RUNNERS}/elsewhere/CrossOver/x`]: 'elsewhere' },
      links: { [DRM_RUNNER]: 'elsewhere' }
    }),
    () => [NOT_IN_USE]
  ),
  ensureCase(
    'build-drm-cp-falls-back-to-a-plain-copy',
    DRM_OPTS,
    DRM_SEED,
    () => [
      cpReply('half-copy', toolReply.failed(1, 'clonefile failed')),
      ...drmBuild(),
      ...bothDumps()
    ]
  ),
  ensureCase('build-drm-both-copies-fail', DRM_OPTS, DRM_SEED, () => [
    toolReply.failed(1, 'clonefile failed'),
    toolReply.failed(2, 'copy failed: no space left on device')
  ]),
  ensureCase(
    'build-drm-the-first-copy-times-out-and-is-not-retried',
    DRM_OPTS,
    DRM_SEED,
    () => [toolReply.timedOut()]
  ),
  ensureCase(
    'build-drm-the-first-copy-is-cancelled-and-is-not-retried',
    DRM_OPTS,
    DRM_SEED,
    () => [toolReply.aborted()]
  ),
  ensureCase(
    'build-drm-the-fallback-copy-times-out',
    DRM_OPTS,
    DRM_SEED,
    () => [toolReply.failed(1, 'clonefile failed'), toolReply.timedOut()]
  ),
  ensureCase(
    'build-drm-the-copy-does-not-keep-the-mtime',
    DRM_OPTS,
    DRM_SEED,
    () => [...drmBuild(cpReply('copy-fresh-mtime')), ...bothDumps()]
  ),
  ensureCase(
    'build-drm-the-patch-is-refused',
    {
      ...DRM_OPTS,
      patch: { status: 'refused', reason: 'stolen bytes differ' }
    },
    DRM_SEED,
    () => [cpReply()]
  ),
  ensureCase(
    'build-drm-the-patch-misses-the-pinned-hash',
    { ...DRM_OPTS, patch: { status: 'patched', text: 'some other bytes' } },
    DRM_SEED,
    () => [cpReply()]
  ),
  ensureCase(
    'build-drm-the-component-dll-is-a-link',
    DRM_OPTS,
    merge(without(DRM_SEED, `${COMPONENT}/lsteamclient.dll`), {
      files: { [`${COMPONENT}/real.dll`]: 'lsteamclient dll bytes' },
      links: { [`${COMPONENT}/lsteamclient.dll`]: 'real.dll' }
    }),
    () => [cpReply()]
  ),
  ensureCase(
    'build-drm-the-detour-payload-is-too-large',
    DRM_OPTS,
    merge(DRM_SEED, {
      files: { [`${COMPONENT}/detour-cx${BUILD}.bin`]: 'x'.repeat(5000) }
    }),
    () => [cpReply()]
  ),
  ensureCase(
    'build-drm-lsteamclient-so-is-still-signed',
    DRM_OPTS,
    DRM_SEED,
    () => [cpReply(), toolReply.ok(), toolReply.ok('Identifier=lsteamclient')]
  ),
  ensureCase(
    'build-drm-removing-the-signature-fails',
    DRM_OPTS,
    DRM_SEED,
    () => [cpReply(), toolReply.failed(1, 'codesign: boom')]
  ),
  ensureCase(
    'build-drm-removing-the-signature-times-out',
    DRM_OPTS,
    DRM_SEED,
    () => [cpReply(), toolReply.timedOut()]
  ),
  ensureCase(
    'build-drm-an-unsigned-file-is-no-failure',
    DRM_OPTS,
    DRM_SEED,
    () => [
      cpReply(),
      toolReply.failed(1, 'lsteamclient.so: code object is not signed at all'),
      SO_UNSIGNED,
      ...resignOk(),
      ...resignOk(),
      ...scrubOk(),
      ...bothDumps()
    ]
  ),
  ensureCase(
    'build-drm-the-loader-dump-is-unreadable',
    DRM_OPTS,
    DRM_SEED,
    () => [
      cpReply(),
      toolReply.ok(),
      SO_UNSIGNED,
      toolReply.failed(1, 'dump failed')
    ]
  ),
  ensureCase(
    'build-drm-the-loader-holds-an-unexpected-key',
    DRM_OPTS,
    DRM_SEED,
    () => [cpReply(), toolReply.ok(), SO_UNSIGNED, dumpOk([...STOCK5, KEY_A])]
  ),
  ensureCase('build-drm-the-loader-re-sign-fails', DRM_OPTS, DRM_SEED, () => [
    cpReply(),
    toolReply.ok(),
    SO_UNSIGNED,
    dumpOk(STOCK5),
    toolReply.failed(1, 'codesign: resign boom')
  ]),
  ensureCase(
    'build-drm-the-wineloader-re-sign-fails-and-the-build-goes-on',
    DRM_OPTS,
    DRM_SEED,
    () => [
      cpReply(),
      toolReply.ok(),
      SO_UNSIGNED,
      ...resignOk(),
      dumpOk(STOCK5),
      toolReply.failed(1, 'codesign: resign boom'),
      ...scrubOk(),
      dumpOk(SIX_KEYS)
    ]
  ),
  ensureCase(
    'build-drm-the-wineloader-dump-times-out-and-the-build-goes-on',
    DRM_OPTS,
    DRM_SEED,
    () => [
      cpReply(),
      toolReply.ok(),
      SO_UNSIGNED,
      ...resignOk(),
      toolReply.timedOut(),
      ...scrubOk(),
      dumpOk(SIX_KEYS)
    ]
  ),
  ensureCase(
    'build-drm-a-quarantine-attribute-remains',
    DRM_OPTS,
    DRM_SEED,
    () => [
      cpReply(),
      toolReply.ok(),
      SO_UNSIGNED,
      ...resignOk(),
      ...resignOk(),
      toolReply.ok(),
      toolReply.ok(),
      toolReply.ok(''),
      toolReply.ok('com.apple.quarantine\n')
    ]
  ),
  ensureCase('build-drm-the-scrub-times-out', DRM_OPTS, DRM_SEED, () => [
    cpReply(),
    toolReply.ok(),
    SO_UNSIGNED,
    ...resignOk(),
    ...resignOk(),
    toolReply.timedOut()
  ]),
  ensureCase(
    'build-drm-a-provenance-attribute-is-tolerated',
    DRM_OPTS,
    DRM_SEED,
    () => [
      cpReply(),
      toolReply.ok(),
      SO_UNSIGNED,
      ...resignOk(),
      ...resignOk(),
      toolReply.ok(),
      toolReply.ok(),
      toolReply.ok(''),
      toolReply.ok('com.apple.provenance\n'),
      toolReply.ok(''),
      toolReply.ok(''),
      toolReply.ok(''),
      ...bothDumps()
    ]
  ),
  ensureCase(
    'build-drm-the-fresh-runner-fails-verification',
    DRM_OPTS,
    DRM_SEED,
    () => [...drmBuild(), dumpOk(STOCK5)]
  ),
  ensureCase(
    'build-drm-the-bin-link-points-elsewhere',
    DRM_OPTS,
    merge(DRM_SEED, {
      dirs: [`${CX}/Elsewhere`],
      links: { [`${CX}/bin`]: 'Elsewhere' }
    }),
    () => [cpReply()]
  ),
  ensureCase(
    'build-drm-a-program-is-not-executable',
    DRM_OPTS,
    merge(DRM_SEED, { modes: { [`${HOSTED}/wineserver`]: 0o644 } }),
    () => [cpReply()]
  ),
  ensureCase(
    'build-drm-the-cloned-ntdll-differs-from-the-installed-one',
    { ...DRM_OPTS, cleanNtdllSha256: sha256('another ntdll') },
    DRM_SEED,
    () => [cpReply()]
  ),
  ensureCase(
    'build-drm-an-app-folder-that-is-not-absolute',
    { ...DRM_OPTS, rawAppFolder: 'relative/app folder' },
    DRM_SEED,
    () => []
  ),
  ensureCase(
    'build-drm-a-build-that-is-not-a-version',
    { ...DRM_OPTS, build: 'banana' },
    DRM_SEED,
    () => []
  ),
  ensureCase(
    'build-drm-the-runners-root-is-a-link',
    DRM_OPTS,
    merge(DRM_SEED, {
      dirs: [`${APPF}/steam-bridge/drm/elsewhere`],
      links: { [DRM_RUNNERS]: 'elsewhere' }
    }),
    () => []
  )
]

const buildOverlayCases: CloneCase[] = [
  ensureCase('build-overlay-fresh', OVERLAY_OPTS, OVERLAY_SEED, () => [
    ...overlayBuild(),
    ...bothDumps()
  ]),
  ensureCase(
    'build-overlay-fresh-prunes-the-stale-and-keeps-the-running',
    OVERLAY_OPTS,
    merge(OVERLAY_SEED, staleTree(OVERLAY_RUNNERS)),
    (c) => [
      ...overlayBuild(),
      ...bothDumps(),
      listing(c, `${OVERLAY_RUNNERS}/crossover-24.0.0.1`)
    ]
  ),
  ensureCase(
    'build-overlay-keeps-every-key-the-loader-holds',
    OVERLAY_OPTS,
    OVERLAY_SEED,
    () => [
      cpReply(),
      ...resignOk([...STOCK5, KEY_A], [...SIX_KEYS, KEY_A]),
      ...resignOk(),
      ...scrubOk(),
      ...bothDumps()
    ]
  ),
  ensureCase(
    'build-overlay-cached',
    OVERLAY_OPTS,
    WORLD_OVERLAY.seed,
    () => WORLD_OVERLAY.dumps
  ),
  ensureCase(
    'build-overlay-cached-prunes-the-stale',
    OVERLAY_OPTS,
    merge(WORLD_OVERLAY.seed, staleTree(OVERLAY_RUNNERS)),
    (c) => [
      ...WORLD_OVERLAY.dumps,
      listing(c, `${OVERLAY_RUNNERS}/crossover-24.0.0.1`)
    ]
  ),
  ensureCase(
    'build-overlay-refused-runner-is-removed-and-rebuilt',
    OVERLAY_OPTS,
    merge(OVERLAY_SEED, brokenRunner(OVERLAY_RUNNER, 'overlay-0')),
    () => [NOT_IN_USE, ...overlayBuild(), ...bothDumps()]
  ),
  ensureCase(
    'build-overlay-refused-runner-in-use-is-not-replaced',
    OVERLAY_OPTS,
    merge(OVERLAY_SEED, brokenRunner(OVERLAY_RUNNER, 'overlay-0')),
    (c) => [listing(c, OVERLAY_RUNNER)]
  ),
  ensureCase(
    'build-overlay-cp-falls-back-to-a-plain-copy',
    OVERLAY_OPTS,
    OVERLAY_SEED,
    () => [
      cpReply('half-copy', toolReply.failed(1, 'clonefile failed')),
      ...overlayBuild(),
      ...bothDumps()
    ]
  ),
  ensureCase(
    'build-overlay-the-copy-times-out',
    OVERLAY_OPTS,
    OVERLAY_SEED,
    () => [toolReply.timedOut()]
  ),
  ensureCase(
    'build-overlay-both-copies-fail',
    OVERLAY_OPTS,
    OVERLAY_SEED,
    () => [
      toolReply.failed(1, 'clonefile failed'),
      toolReply.failed(1, 'plain copy failed')
    ]
  ),
  ensureCase(
    'build-overlay-the-loader-dump-is-unreadable',
    OVERLAY_OPTS,
    OVERLAY_SEED,
    () => [cpReply(), toolReply.failed(1, 'dump failed')]
  ),
  ensureCase(
    'build-overlay-the-wineloader-re-sign-is-required',
    OVERLAY_OPTS,
    OVERLAY_SEED,
    () => [
      cpReply(),
      ...resignOk(),
      dumpOk(STOCK5),
      toolReply.failed(1, 'codesign: resign boom')
    ]
  ),
  ensureCase(
    'build-overlay-a-quarantine-attribute-remains',
    OVERLAY_OPTS,
    OVERLAY_SEED,
    () => [
      cpReply(),
      ...resignOk(),
      ...resignOk(),
      toolReply.ok(),
      toolReply.ok(),
      toolReply.ok('com.apple.quarantine\n')
    ]
  ),
  ensureCase(
    'build-overlay-the-fresh-runner-fails-verification',
    OVERLAY_OPTS,
    OVERLAY_SEED,
    () => [...overlayBuild(), dumpOk(STOCK5)]
  ),
  ensureCase(
    'build-overlay-the-bin-link-points-elsewhere',
    OVERLAY_OPTS,
    merge(OVERLAY_SEED, {
      dirs: [`${CX}/Elsewhere`],
      links: { [`${CX}/bin`]: 'Elsewhere' }
    }),
    () => [cpReply()]
  ),
  ensureCase(
    'build-overlay-an-app-folder-that-is-not-absolute',
    { ...OVERLAY_OPTS, rawAppFolder: 'relative/app folder' },
    OVERLAY_SEED,
    () => []
  ),
  ensureCase(
    'build-overlay-a-build-that-is-not-a-version',
    { ...OVERLAY_OPTS, build: 'banana' },
    OVERLAY_SEED,
    () => []
  ),
  ensureCase(
    'build-overlay-the-runners-root-is-a-link',
    OVERLAY_OPTS,
    merge(OVERLAY_SEED, {
      dirs: [`${APPF}/steam-bridge/overlay/elsewhere`],
      links: { [OVERLAY_RUNNERS]: 'elsewhere' }
    }),
    () => []
  )
]

// ---------------------------------------------------------------------------------------------
// The case list
// ---------------------------------------------------------------------------------------------

const CASES: CloneCase[] = [
  ...detectCases,
  ...drmCases,
  ...overlayCases,
  ...dumpCases,
  ...resignCases,
  ...scrubCases,
  ...inUseCases,
  ...removeCases,
  ...runnerCases,
  ...buildDrmCases,
  ...buildOverlayCases
]

const CASE_IDS = CASES.map((c) => c.id)

// ---------------------------------------------------------------------------------------------
// The recorder
// ---------------------------------------------------------------------------------------------

/** The members every ready shape carries, in the order the TypeScript builds them. */
const readyShape = (
  ready: RunnerReady,
  extra: Record<string, unknown> = {}
): Record<string, unknown> => ({
  crossoverBuild: ready.crossoverBuild,
  runnerDir: ready.runnerDir,
  cxRoot: ready.cxRoot,
  wrapperBin: ready.wrapperBin,
  wineloaderBin: ready.wineloaderBin,
  wineserverBin: ready.wineserverBin,
  windowsDllDir: ready.windowsDllDir,
  unixDllDir: ready.unixDllDir,
  source: ready.source,
  ...extra
})

async function runCase(
  p: SteamBridgeOracleProfile,
  def: CloneCase
): Promise<{ seed: GoldenSeed; steps: GoldenStep[] }> {
  const rig = createCloneRig(p)
  const record = seedCloneTree(p, def.seed)
  const steps: GoldenStep[] = []
  const rec = (op: string, input: unknown, result: unknown): void => {
    steps.push(recordStep(p, op, input, result))
  }
  /** A HOME-relative path as text: `..` segments are kept, so an escape stays one. */
  const at = (path: string): string => `${p.home}/${path}`
  const signer: RunnerEntitlementSigner = createRunnerEntitlementSigner()
  const ctx: Ctx = {
    home: p.home,
    rig,
    lastPlist: null,
    signReply: (reply) => (argv) => {
      const path = argv[argv.indexOf('--entitlements') + 1]
      if (path) {
        ctx.lastPlist = {
          text: readFileSync(path, 'utf8'),
          mode: statSync(path).mode & 0o777
        }
      }
      return reply
    },
    detect: async (policy, opts) => {
      const platform = opts.platform ?? 'darwin'
      const resolve = (): Promise<string | undefined> =>
        Promise.resolve(opts.binDir ?? undefined)
      const base = {
        runTool: rig.runTool,
        runner: { run: () => Promise.reject(new Error('unscripted runner')) },
        requestRustInvoke: p.requestRustInvoke,
        resolveCrossoverBinDir: resolve,
        platform
      }
      const input = {
        policy,
        binDir: opts.binDir,
        appFolder: opts.appFolder ?? null,
        platform
      }
      if (policy === 'drm') {
        const got = await detectAllowedCrossover(
          {
            ...(opts.binDir ? { crossoverBinDir: opts.binDir } : {}),
            ...(opts.appFolder ? { appFolder: opts.appFolder } : {})
          },
          { ...base, findRow: standInFinder } as unknown as Parameters<
            typeof detectAllowedCrossover
          >[1]
        )
        rec(
          'detect_crossover',
          input,
          got.status === 'ok'
            ? {
                status: 'ok',
                appPath: got.appPath,
                cxRoot: got.cxRoot,
                binDir: got.binDir,
                crossoverBuild: got.crossoverBuild,
                cleanNtdllSha256: got.cleanNtdllSha256,
                rowBuild: got.row.crossoverBuild,
                patchedSha256: got.row.patchedSha256,
                supportedBuilds: got.supportedBuilds
              }
            : { status: 'error', step: got.step, cause: got.cause }
        )
        return
      }
      const got = await detectCrossoverForOverlay(
        {
          appFolder: opts.appFolder ?? '',
          ...(opts.binDir ? { crossoverBinDir: opts.binDir } : {})
        },
        base as unknown as Parameters<typeof detectCrossoverForOverlay>[1]
      )
      rec(
        'detect_crossover',
        input,
        got.status === 'ok'
          ? {
              status: 'ok',
              appPath: got.crossover.appPath,
              cxRoot: got.crossover.cxRoot,
              binDir: got.crossover.binDir,
              crossoverBuild: got.crossover.crossoverBuild
            }
          : { status: 'error', step: got.step, cause: got.cause }
      )
    },
    bundleVersion: async (appPath) => {
      const app = at(appPath)
      const got = await readCrossoverBundleVersion(
        rig.runTool,
        app,
        RUNNER_TIMEOUTS.plutil
      )
      rec('read_crossover_bundle_version', { appPath: app }, got)
    },
    buildPattern: (value) => {
      rec('crossover_build_pattern', { value }, CROSSOVER_BUILD_RE.test(value))
    },
    verifyDrm: async (w) => {
      const runnerDir = at(DRM_RUNNER)
      const e = w.expect
      const expectIn = {
        crossoverBuild: e.crossoverBuild,
        cleanNtdllSha256: e.cleanNtdllSha256,
        patchedNtdllSha256: e.patchedNtdllSha256,
        cxRoot: at(e.cxRoot),
        componentId: e.componentId,
        lsteamclientDll: at(e.lsteamclientDll),
        lsteamclientSo: at(e.lsteamclientSo)
      }
      const got = await verifyRunnerClone(
        runnerDir,
        {
          crossover: {
            crossoverBuild: e.crossoverBuild,
            cleanNtdllSha256: e.cleanNtdllSha256,
            cxRoot: expectIn.cxRoot,
            row: { patchedSha256: e.patchedNtdllSha256 }
          } as unknown as CrossoverAllowed,
          component: {
            componentId: e.componentId,
            files: {
              lsteamclientDll: expectIn.lsteamclientDll,
              lsteamclientSo: expectIn.lsteamclientSo,
              detourPayload: ''
            }
          }
        },
        rig.runTool
      )
      let result: unknown
      if (got.ok) {
        // What `runFront` builds for a cached clone: the marker's `wineloaderResigned`, read once more.
        const marker = JSON.parse(
          readFileSync(join(runnerDir, RUNNER_MARKER_FILE), 'utf8')
        ) as { wineloaderResigned?: unknown }
        const ready = readyFor(
          join(runnerDir, 'CrossOver'),
          runnerDir,
          e.crossoverBuild,
          {
            source: 'cache',
            wineloaderResigned: marker.wineloaderResigned === true
          }
        )
        result = {
          ok: true,
          ready: readyShape(ready, {
            wineloaderResigned: ready.wineloaderResigned
          })
        }
      } else {
        result = { ok: false, reason: got.reason }
      }
      rec(
        'verify_runner',
        { policy: 'drm', runnerDir, expect: expectIn },
        result
      )
    },
    verifyOverlay: async () => {
      const runnerDir = at(OVERLAY_RUNNER)
      const crossover: OverlayCrossover = {
        appPath: at(APP),
        cxRoot: at(CX),
        binDir: at(BIN),
        crossoverBuild: BUILD
      }
      const got = await verifyOverlayRunnerClone(
        runnerDir,
        crossover,
        rig.runTool
      )
      const result = got.ok
        ? {
            ok: true,
            ready: readyShape(
              readyFor(join(runnerDir, 'CrossOver'), runnerDir, BUILD, {
                source: 'cache'
              })
            )
          }
        : { ok: false, reason: got.reason }
      rec(
        'verify_runner',
        {
          policy: 'overlay',
          runnerDir,
          expect: { crossoverBuild: BUILD, cxRoot: crossover.cxRoot }
        },
        result
      )
    },
    dump: async (loader) => {
      const path = at(loader)
      const keys = await dumpLoaderEntitlements(
        rig.runTool,
        path,
        RUNNER_TIMEOUTS.codesign
      )
      rec('dump_loader_entitlements', { loader: path }, keys)
    },
    resign: async (loader, partial, mode) => {
      ctx.lastPlist = null
      const loaderPath = at(loader)
      const partialPath = at(partial)
      const got = await signer.resignLoader(
        rig.runTool,
        loaderPath,
        partialPath,
        RUNNER_TIMEOUTS.codesign,
        mode
      )
      rec(
        'resign_loader',
        { loader: loaderPath, partial: partialPath, mode },
        got.ok
          ? { ok: true, keys: got.keys, plist: ctx.lastPlist }
          : { ok: false, cause: got.cause }
      )
    },
    scrub: async (dest) => {
      const path = at(dest)
      const got = await scrubCloneXattrs(
        rig.runTool,
        path,
        RUNNER_TIMEOUTS.xattr
      )
      rec(
        'scrub_clone_xattrs',
        { dest: path },
        got.ok
          ? { ok: true, provenanceRemaining: got.provenanceRemaining }
          : { ok: false, cause: got.cause }
      )
    },
    inUse: async (dir) => {
      const path = at(dir)
      const got = await isPathInUse(path, rig.runTool, RUNNER_TIMEOUTS.ps)
      rec('is_path_in_use', { dir: path }, got)
    },
    safeRemove: async (root, target) => {
      const input = { root: at(root), target: at(target) }
      const got = await safeRemove(input.root, input.target)
      rec('safe_remove', input, got)
    },
    removeInside: async (root, target) => {
      const input = { root: at(root), target: at(target) }
      await removeInside(input.root, input.target)
      rec('remove_inside', input, null)
    },
    ensure: async (o) => {
      const build = o.build ?? BUILD
      const appFolder = o.rawAppFolder ?? at(APPF)
      const names = [...(o.suffixes ?? ['AbC123'])]
      // `mkdtemp` is the one random name in a build: pin it, so the argv of every tool run is the same on every recording.
      const mkdtemp = jest.spyOn(fsp, 'mkdtemp').mockImplementation((async (
        prefix: string
      ) => {
        const dir = `${prefix}${names.shift() ?? 'ZzZzZz'}`
        await fsp.mkdir(dir, { mode: 0o700 })
        return dir
      }) as unknown as typeof fsp.mkdtemp)
      const aborts = {
        create: () => new AbortController(),
        delete: () => undefined
      } as never
      const signer = createRunnerEntitlementSigner()
      const patch: PatchAnswer = o.patch ?? { status: 'patched', text: PATCHED }
      let patchCall: Record<string, string> | null = null
      const input: Record<string, unknown> = {
        policy: o.policy,
        appFolder,
        crossover: {
          appPath: at(APP),
          cxRoot: at(CX),
          binDir: at(BIN),
          crossoverBuild: build,
          ...(o.policy === 'drm'
            ? {
                cleanNtdllSha256: o.cleanNtdllSha256 ?? sha256(CLEAN),
                patchedSha256: sha256(PATCHED)
              }
            : {})
        },
        componentDir: o.policy === 'drm' ? at(COMPONENT) : null,
        patch: o.policy === 'drm' ? patch : null,
        suffixes: o.suffixes ?? ['AbC123']
      }
      let result: unknown
      try {
        if (o.policy === 'drm') {
          const dir = at(COMPONENT)
          const component: RunnerComponentInput = {
            componentId: COMPONENT_ID,
            files: {
              lsteamclientDll: join(dir, 'lsteamclient.dll'),
              lsteamclientSo: join(dir, 'lsteamclient.so'),
              detourPayload: join(dir, `detour-cx${BUILD}.bin`)
            }
          }
          const row: NtdllPatchRow = {
            ...PINNED,
            patchedSha256: sha256(PATCHED)
          }
          const crossover = {
            appPath: at(APP),
            cxRoot: at(CX),
            binDir: at(BIN),
            crossoverBuild: build,
            cleanNtdllSha256: o.cleanNtdllSha256 ?? sha256(CLEAN),
            row,
            supportedBuilds: [BUILD]
          } as CrossoverAllowed
          const flights = createRunnerCloneFlights({ signer, aborts })
          const got = await flights.ensureRunnerClone(
            { appFolder, crossover, component },
            {
              runTool: rig.runTool,
              applyPatch: (clean, payload, r) => {
                patchCall = {
                  cleanSha256: sha256(clean.toString('utf8')),
                  payloadSha256: sha256(payload.toString('utf8')),
                  rowPatchedSha256: r.patchedSha256
                }
                return patch.status === 'patched'
                  ? { status: 'patched', bytes: Buffer.from(patch.text) }
                  : { status: 'refused', reason: patch.reason }
              }
            }
          )
          result =
            got.status === 'ok'
              ? {
                  status: 'ok',
                  ready: {
                    ...readyShape(got, {
                      wineloaderResigned: got.wineloaderResigned,
                      cloneMethod: got.cloneMethod,
                      provenanceRemaining: got.provenanceRemaining,
                      pruned: [...got.pruned].sort(),
                      pruneSkipped: [...got.pruneSkipped].sort()
                    })
                  }
                }
              : { status: 'error', step: got.step, cause: got.cause }
        } else {
          const crossover: OverlayCrossover = {
            appPath: at(APP),
            cxRoot: at(CX),
            binDir: at(BIN),
            crossoverBuild: build
          }
          const flights = createOverlayRunnerCloneFlights({ signer, aborts })
          const got = await flights.ensureOverlayRunnerClone(
            { appFolder, crossover },
            { runTool: rig.runTool }
          )
          result =
            got.status === 'ok'
              ? {
                  status: 'ok',
                  ready: {
                    ...readyShape(got.runner as unknown as RunnerReady, {
                      cloneMethod: got.runner.cloneMethod,
                      provenanceRemaining: got.runner.provenanceRemaining
                    })
                  }
                }
              : { status: 'error', step: got.step, cause: got.cause }
        }
      } finally {
        mkdtemp.mockRestore()
      }
      const ok = result as { status: string; ready?: { source?: string } }
      const marker = join(
        at(o.policy === 'drm' ? DRM_RUNNER : OVERLAY_RUNNER),
        RUNNER_MARKER_FILE
      )
      const built = ok.status === 'ok' && ok.ready?.source === 'clone'
      steps.push({
        ...recordStep(p, 'ensure_runner', input, {
          ...(result as Record<string, unknown>),
          ...(built && existsSync(marker)
            ? { markerMode: statSync(marker).mode & 0o777 }
            : {}),
          patchCall
        }),
        tree: bottlesManifest(p.home).filter((e) =>
          /^(Applications|Library)(\/|$)/.test(e.path)
        )
      })
    },
    runnerInstallation: (runner, kind) => {
      rec(
        'drm_runner_wine_installation',
        { runner, kind },
        drmRunnerWineInstallation(runner, DRM_LAUNCH_FORM, kind)
      )
    },
    runnerSettings: (input) => {
      const global = input.global as unknown as GameSettings
      const deps = {
        config: { getSettings: () => global },
        steamBottle: { resolveCrossoverWine: () => input.crossoverWine },
        paths: { userHome: p.home },
        steamLaunchRuntime: { drmRunners: createDrmBridgeRunners() }
      } as unknown as BridgeBottleDeps
      let result: unknown
      try {
        const s = getDrmBridgeBottleSettings(
          deps,
          input.appId,
          input.runner,
          DRM_LAUNCH_FORM,
          input.kind
        )
        // The Rust view of the settings cannot tell an absent list or prefix from an empty one, so neither can the record.
        result = {
          status: 'ok',
          wineVersion: s.wineVersion,
          wineCrossoverBottle: s.wineCrossoverBottle,
          enviromentOptions: s.enviromentOptions ?? [],
          winePrefix: s.winePrefix ?? ''
        }
      } catch {
        result = { status: 'refused' }
      }
      rec(
        'drm_runner_settings',
        {
          appId: input.appId,
          kind: input.kind,
          runner: input.runner,
          global: input.global,
          crossoverWine: input.crossoverWine
        },
        result
      )
    }
  }
  await def.run(ctx)
  rig.finish()
  return {
    seed: {
      config: Object.keys(record.config).length > 0 ? record.config : null,
      library: null,
      stores: {},
      files: record.files
    },
    steps
  }
}

describe('steam bridge oracle: clone', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(steps.length).toBeGreaterThan(0)
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag ?? 'none',
          seed,
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, CLONE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, CLONE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, CLONE_FLOOR)
  })

  it('pins the supported build the detect cases stand in for', () => {
    expect(PINNED.crossoverBuild).toBe('26.3.0.39832')
  })

  it('names every case once', () => {
    expect(new Set(CASE_IDS).size).toBe(CASE_IDS.length)
  })
})
