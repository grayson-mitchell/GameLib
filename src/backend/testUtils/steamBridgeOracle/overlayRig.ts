/**
 * The 97.2 rig for the overlay's file effects (Phase 97.2-02): the fake-HOME rig the real TypeScript
 * `checkOverlayInputs` (`overlayLaunch.ts`) and `openOverlayWineLog` (`overlayWineLog.ts`) run over. It is the overlay
 * recorders' only rig, a sibling of `drmRig.ts` and `headRig.ts` (neither is edited). The profile underneath is
 * `createFakeHomeProfile()`'s, opened by `withSteamBridgeOracleProfile`; nothing here spawns a process, reaches the
 * network or reads the operator's real profile.
 *
 * What it seeds. Every step of a case gets a fresh "slot", `<HOME>/overlay-files/<slot>/`, so one case can record several
 * trees and none sees another's. Inside a slot the layout is a contract with the Rust replay (`golden_overlay_files.rs`
 * rebuilds it from the recorded seed alone):
 *
 * - `seedSteamDylibDir`: `<slot>/steam-dir/{steamloader,gameoverlayrenderer}.dylib`. Each is one of `file` (a regular file),
 *   `dir` (a directory), `missing`, `symlink-to-file` (a link to the regular file `<slot>/real/<name>`) or
 *   `symlink-dangling` (a link to nothing).
 * - `seedOverlayShim`: `<slot>/shim/overlay_shim.dylib`, the same five kinds.
 * - `seedOverlayTraceRoot`: the app folder `<slot>/app`, whose overlay trace root is
 *   `<slot>/app/steam-bridge/overlay/trace`. The root is `missing`, `dir` (made 0700), `dir-0755`, `symlink-to-dir` (a link
 *   to `<slot>/outside`, made first), `symlink-dangling` or `file`. Its `existing` entries are made through the root's own
 *   path, so beneath a `symlink-to-dir` root they land in `<slot>/outside`. An entry is a `file` (its text is its own
 *   name), a `dir-with-file` (a directory holding `keep.txt`, so a manifest, which lists files, shows it), a
 *   `symlink-to-file` (to `<slot>/real/<name>`) or a `symlink-dangling`.
 * - `manifestOf` is `fixtureTrees.treeManifest`: every file under a slot as `{ path, size }` (a link is
 *   `{ path, size: 0, link: true }`, never what it points at), the tree a step records after the call.
 *
 * A seed is a plain value (`SteamDylibSeed`, `TraceRootSeed`), never an absolute path, so a golden holds what the case
 * built and a Rust replay builds the identical tree.
 *
 * 97.2-04 adds the prepare rig (`runPrepareCase`, below): the real `prepareTcpOverlay` over a fake HOME with the tool
 * runner, the Rust seam and the toasts scripted and recorded in one ordered list.
 */
import {
  chmodSync,
  mkdirSync,
  symlinkSync,
  writeFileSync,
  existsSync,
  promises as fsp
} from 'fs'
import { createHash } from 'crypto'
import { join, relative } from 'path'
import type { GameSettings } from 'common/types'
import type {
  EngineSelection,
  RunTool,
  RunToolResult
} from 'common/types/engine'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { createTestGlobalConfig } from 'backend/testUtils/testConfig'
import { createTestAppPaths } from 'backend/testUtils/testAppPaths'
import { createTestSteamBottle } from 'backend/testUtils/testSteamBottle'
import { createTestBridgeRuntime } from 'backend/testUtils/testBridgeRuntime'
import { createTestSteamLaunchRuntime } from 'backend/testUtils/testSteamLaunchRuntime'
import {
  DYLD_ENTITLEMENT,
  STOCK_LOADER_ENTITLEMENTS
} from 'backend/storeManagers/steam/bridge/drm/runnerEntitlements'
import {
  overlayInputArg,
  prepareTcpOverlay
} from 'backend/storeManagers/steam/bridge/overlay/launchOverlay'
import { prepareOverlayTokens } from 'backend/storeManagers/steam/bridge/overlay/overlayLaunch'
import {
  getBridgeBottleSettings,
  type DrmBridgeRunner
} from 'backend/storeManagers/steam/bridgeBottle'
import * as bridgeBottleModule from 'backend/storeManagers/steam/bridgeBottle'
import { bridgeBottleFacts } from 'backend/storeManagers/steam/bridgeBottleLifecycle'
import type { SteamGameHandle } from 'backend/storeManagers/steam/router/steamGameHandle'
import {
  RUST_ENGINE_CX_RESOLVE_BIN_DIR,
  RUST_ENGINE_STATE_PUBLISH_OVERLAY_NOTICE,
  RUST_STEAMBRIDGE_BOTTLE_STOP
} from 'common/types/sidecarTransport'
import {
  recordStep,
  seedFiles,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from './harness'
import {
  cpReply,
  seedCloneTree,
  toolReply,
  type CloneSeedRecord,
  type CloneTreeSeed
} from './drmRig'
import { seedKnownFix, seedOverlayOverride } from './headRig'

export { treeManifest as manifestOf } from './fixtureTrees'

/** What sits at one seeded name. */
export type SeedKind =
  | 'file'
  | 'dir'
  | 'missing'
  | 'symlink-to-file'
  | 'symlink-dangling'

/** What an `existing` entry of the trace root is. */
export type TraceEntryKind =
  | 'file'
  | 'dir-with-file'
  | 'symlink-to-file'
  | 'symlink-dangling'

export interface TraceEntrySeed {
  name: string
  kind: TraceEntryKind
}

/** What the trace root itself is. */
export type TraceRootKind =
  | 'missing'
  | 'dir'
  | 'dir-0755'
  | 'symlink-to-dir'
  | 'symlink-dangling'
  | 'file'

export interface TraceRootSeed {
  root: TraceRootKind
  existing?: TraceEntrySeed[]
}

export interface SteamDylibSeed {
  loader: SeedKind
  renderer: SeedKind
}

export const STEAM_DYLIB_NAMES = [
  'steamloader.dylib',
  'gameoverlayrenderer.dylib'
] as const

/** The overlay trace root's components under an app folder (`overlayPaths.ts`). */
const TRACE_COMPONENTS = ['steam-bridge', 'overlay', 'trace'] as const

/** A path segment that is one plain name. */
function assertPlain(what: string, value: string): void {
  if (
    value.length === 0 ||
    value === '.' ||
    value === '..' ||
    /[\\/\0]/.test(value)
  ) {
    throw new Error(`${what} ${JSON.stringify(value)} is not a plain name`)
  }
}

/** `<HOME>/overlay-files/<slot>`, the directory a step's tree lives in (made when missing). */
export function slotDir(
  profile: SteamBridgeOracleProfile,
  slot: string
): string {
  assertPlain('overlay rig slot', slot)
  const dir = join(profile.home, 'overlay-files', slot)
  mkdirSync(dir, { recursive: true })
  return dir
}

function seedName(
  slot: string,
  dir: string,
  name: string,
  kind: SeedKind
): void {
  const at = join(dir, name)
  if (kind === 'missing') return
  if (kind === 'file') {
    writeFileSync(at, `${name}\n`)
  } else if (kind === 'dir') {
    mkdirSync(at)
  } else if (kind === 'symlink-to-file') {
    const real = join(slot, 'real')
    mkdirSync(real, { recursive: true })
    writeFileSync(join(real, name), `${name}\n`)
    symlinkSync(join(real, name), at)
  } else {
    symlinkSync(join(slot, 'nowhere', name), at)
  }
}

/**
 * Seeds Mac Steam's dylib directory `<slot>/steam-dir` with the two dylibs `checkOverlayInputs` reads and answers the
 * directory.
 */
export function seedSteamDylibDir(
  profile: SteamBridgeOracleProfile,
  spec: SteamDylibSeed,
  slot = 'slot'
): string {
  const root = slotDir(profile, slot)
  const dir = join(root, 'steam-dir')
  mkdirSync(dir, { recursive: true })
  seedName(root, dir, STEAM_DYLIB_NAMES[0], spec.loader)
  seedName(root, dir, STEAM_DYLIB_NAMES[1], spec.renderer)
  return dir
}

/** Seeds the overlay shim `<slot>/shim/overlay_shim.dylib` and answers its path (the path whether or not it exists). */
export function seedOverlayShim(
  profile: SteamBridgeOracleProfile,
  kind: SeedKind,
  slot = 'slot'
): string {
  const root = slotDir(profile, slot)
  const dir = join(root, 'shim')
  mkdirSync(dir, { recursive: true })
  seedName(root, dir, 'overlay_shim.dylib', kind)
  return join(dir, 'overlay_shim.dylib')
}

function seedEntry(slot: string, root: string, entry: TraceEntrySeed): void {
  assertPlain('trace entry name', entry.name)
  const at = join(root, entry.name)
  if (entry.kind === 'file') {
    writeFileSync(at, `${entry.name}\n`)
  } else if (entry.kind === 'dir-with-file') {
    mkdirSync(at)
    writeFileSync(join(at, 'keep.txt'), 'keep\n')
  } else if (entry.kind === 'symlink-to-file') {
    const real = join(slot, 'real')
    mkdirSync(real, { recursive: true })
    writeFileSync(join(real, entry.name), `${entry.name}\n`)
    symlinkSync(join(real, entry.name), at)
  } else {
    symlinkSync(join(slot, 'nowhere', entry.name), at)
  }
}

/**
 * Seeds an overlay trace root in `<slot>/app` and answers the app folder and the trace root (the path whether or not
 * it exists).
 */
export function seedOverlayTraceRoot(
  profile: SteamBridgeOracleProfile,
  spec: TraceRootSeed,
  slot = 'slot'
): { appFolder: string; traceRoot: string } {
  const slotRoot = slotDir(profile, slot)
  const appFolder = join(slotRoot, 'app')
  const traceRoot = join(appFolder, ...TRACE_COMPONENTS)
  mkdirSync(join(appFolder, TRACE_COMPONENTS[0], TRACE_COMPONENTS[1]), {
    recursive: true
  })
  if (spec.root === 'dir' || spec.root === 'dir-0755') {
    mkdirSync(traceRoot)
    chmodSync(traceRoot, spec.root === 'dir' ? 0o700 : 0o755)
  } else if (spec.root === 'symlink-to-dir') {
    const outside = join(slotRoot, 'outside')
    mkdirSync(outside)
    symlinkSync(outside, traceRoot)
  } else if (spec.root === 'symlink-dangling') {
    symlinkSync(join(slotRoot, 'nowhere'), traceRoot)
  } else if (spec.root === 'file') {
    writeFileSync(traceRoot, 'not a directory\n')
  }
  if (spec.existing !== undefined && spec.existing.length > 0) {
    if (!existsSync(traceRoot)) {
      throw new Error('existing entries need a trace root that resolves')
    }
    for (const entry of spec.existing) seedEntry(slotRoot, traceRoot, entry)
  }
  return { appFolder, traceRoot }
}

// ---------------------------------------------------------------------------------------------
// The prepare rig (Phase 97.2-04): the real `prepareTcpOverlay` over a fake HOME
// ---------------------------------------------------------------------------------------------
//
// `runPrepareCase` drives the real TypeScript `prepareTcpOverlay` (`launchOverlay.ts`) end to end and records, in one
// ordered list, every effect it reaches outside the fake HOME's files: a tool run (`tool`), the CrossOver bin directory
// lookup (`cx-bin-dir`), a wineserver end (`stop`), the in-app notice push (`publish-notice`), an OS toast (`notify`) and
// a bridge settings re-read (`bridge-settings`). Each call carries `logsBefore`, how many log lines had been logged when
// it was made, so the order of a call against a log line is pinned too (Pitfall 12). The Rust replay
// (`golden_overlay_prepare.rs`) rebuilds the same tree from the golden's seed and answers each of those effects from the
// recording.
//
// The world is a fixed contract with the Rust replay (every path HOME-relative):
// - the app folder is `<HOME>/Library/Application Support/GameLib`, the user's home is `<HOME>`;
// - Mac Steam's dylib directory is `<HOME>/Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS`;
// - the built dylibs are `<HOME>/gamelib-built/{overlay_shim,overlay_input,overlay_input_probe}.dylib`;
// - the installed CrossOver is `<HOME>/Applications/CrossOver.app`, build 26.3.0.39832.
//
// Not recorded: the clone core's own log lines (`overlayRunnerClone: ...`), which the `clone` family holds. The registry's
// `bottle: appId <id> uses overlay runner ...` line is recorded.

export const PREPARE_APP = '206060'
export const PREPARE_BUILD = '26.3.0.39832'

/** The world's paths, HOME-relative. */
export const PREPARE_PATHS = {
  appFolder: 'Library/Application Support/GameLib',
  steamDir:
    'Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS',
  shim: 'gamelib-built/overlay_shim.dylib',
  input: 'gamelib-built/overlay_input.dylib',
  probe: 'gamelib-built/overlay_input_probe.dylib',
  crossoverApp: 'Applications/CrossOver.app'
} as const

const CX = `${PREPARE_PATHS.crossoverApp}/Contents/SharedSupport/CrossOver`
const CX_BIN = `${CX}/bin`
const OVERLAY_RUNNERS = `${PREPARE_PATHS.appFolder}/steam-bridge/overlay/runners`
const OVERLAY_RUNNER = `${OVERLAY_RUNNERS}/crossover-${PREPARE_BUILD}`
const OV_CX = `${OVERLAY_RUNNER}/CrossOver`
const HOSTED = `${CX}/CrossOver-Hosted Application`

const sha256 = (text: string): string =>
  createHash('sha256').update(text).digest('hex')

/** How a seeded file is: present, absent, or a directory in its place. */
export type PrepareFile = 'file' | 'missing' | 'dir'

const SIX_KEYS = [...STOCK_LOADER_ENTITLEMENTS, DYLD_ENTITLEMENT]
const STOCK5 = [...STOCK_LOADER_ENTITLEMENTS]

const dumpXml = (keys: readonly string[]): string =>
  '<?xml version="1.0" encoding="UTF-8"?>\n' +
  '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n' +
  '<plist version="1.0">\n<dict>\n' +
  keys.map((k) => `\t<key>${k}</key>\n\t<true/>\n`).join('') +
  '</dict>\n</plist>\n'

/** One scripted tool answer: a result, or a function of the argv `[tool, ...args]`. */
export type PrepareToolReply =
  | RunToolResult
  | ((argv: string[]) => RunToolResult)

function resign(): PrepareToolReply[] {
  return [
    toolReply.ok(dumpXml(STOCK5)),
    toolReply.ok(),
    toolReply.ok(dumpXml(SIX_KEYS))
  ]
}

/** The tool runs the real overlay clone core makes, named so a case reads as what it does. */
export const prepareTools = {
  /** `plutil` reading the installed CrossOver's `CFBundleVersion`. */
  detect: (build: string = PREPARE_BUILD): PrepareToolReply =>
    toolReply.ok(`${build}\n`),
  /** The verify of a cached clone: the loader's dump, then `bin/wineloader`'s. */
  verify: (): PrepareToolReply[] => [
    toolReply.ok(dumpXml(SIX_KEYS)),
    toolReply.ok(dumpXml(SIX_KEYS))
  ],
  /** A fresh clone, from its `cp` to the scrub: `cp`, two loader re-signs, the xattr scrub. */
  build: (cp: PrepareToolReply = cpReply()): PrepareToolReply[] => [
    cp,
    ...resign(),
    ...resign(),
    toolReply.ok(),
    toolReply.ok(),
    ...[0, 1, 2, 3, 4].map(() => toolReply.ok(''))
  ],
  /** A loader dump that holds only the five stock keys (a re-sign is needed, or a verify fails). */
  stockDump: (): PrepareToolReply => toolReply.ok(dumpXml(STOCK5))
}

/** A cached overlay clone and the installed loaders it was signed from, as one clone tree. */
function cachedCloneSeed(): CloneTreeSeed {
  return {
    files: {
      [`${CX}/lib/wine/x86_64-unix/wine`]: 'installed wine loader',
      [`${CX}/bin/wineloader`]: 'installed wineloader',
      [`${OV_CX}/lib/wine/x86_64-unix/wine`]: 'signed wine loader',
      [`${OV_CX}/bin/wineloader`]: 'signed wineloader',
      [`${OVERLAY_RUNNER}/gamelib-runner.json`]: JSON.stringify(
        {
          schema: 'overlay-1',
          crossoverBuild: PREPARE_BUILD,
          wineLoaderSha256: sha256('signed wine loader'),
          wineloaderSha256: sha256('signed wineloader'),
          sourceWineLoaderSha256: sha256('installed wine loader'),
          sourceWineloaderSha256: sha256('installed wineloader'),
          cloneMethod: 'cp -c',
          createdAt: '2026-11-29T12:00:00.000Z'
        },
        null,
        2
      )
    },
    dirs: [PREPARE_PATHS.appFolder]
  }
}

/** The installed CrossOver a fresh build clones from. */
function installedCloneSeed(): CloneTreeSeed {
  return {
    files: {
      [`${CX}/share/wine/wine.inf`]: 'inf',
      [`${HOSTED}/wine`]: 'wine wrapper',
      [`${HOSTED}/wineloader`]: 'wineloader bytes',
      [`${HOSTED}/wineserver`]: 'wineserver bytes',
      [`${CX}/lib/wine/x86_64-unix/wine`]: 'loader bytes'
    },
    modes: {
      [`${HOSTED}/wine`]: 0o755,
      [`${HOSTED}/wineloader`]: 0o755,
      [`${HOSTED}/wineserver`]: 0o755,
      [`${CX}/lib/wine/x86_64-unix/wine`]: 0o755
    },
    links: { [CX_BIN]: 'CrossOver-Hosted Application' },
    mtimes: { [`${CX}/share/wine/wine.inf`]: 1_700_000_000 },
    dirs: [PREPARE_PATHS.appFolder]
  }
}

/** What a registered runner the launch held before is (`previousRunner`). */
export interface PreparePrevious {
  kind: 'overlay' | 'drm'
  build: string
}

/** The engine selection a case registers: a CrossOver one, or a fallback engine with a reason. */
export type PrepareSelection =
  | { kind: 'crossover'; reason: 'cx-healthy' | 'cx-inconclusive' | 'override' }
  | {
      kind: 'pinned'
      reason:
        | 'cx-missing'
        | 'cx-expired'
        | 'cx-broken'
        | 'cx-inconclusive'
        | 'override'
    }

/** What one prepare case scripts. Every member is a plain value the golden's input records. */
export interface PrepareSpec {
  appId?: string
  /** Mac Steam's two dylibs. Default both present. */
  steamDylibs?: { loader: PrepareFile; renderer: PrepareFile }
  /** The built shim, input and probe dylibs. Default present. */
  shim?: PrepareFile
  inputDylib?: PrepareFile
  probeDylib?: PrepareFile
  /** The overlay clone on disk: none (the installed CrossOver to build from), or one that verifies. Default `none`. */
  clone?: 'none' | 'cached'
  /** The user's overlay choice in the title's own config, or absent. */
  override?: 'on' | 'off' | 'garbage'
  /** A known fix that turns the overlay off. */
  knownFixOff?: boolean
  /** The policy read throws (the TypeScript's `overlay policy failed` arm). */
  policyThrows?: boolean
  /** The without-Steam arm (`opts.overlayOff`). */
  overlayOff?: boolean
  /** The engine selection the registry holds for the title. */
  selection?: PrepareSelection
  /** The runner the title held when the launch began. */
  previous?: PreparePrevious
  /** The three overlay variables of the process's environment. */
  env?: { inputFix?: string; probe?: string; experiment?: string }
  /** What the CrossOver locator answers: the installed bin, nothing, or a foreign bin. */
  cxBinDir?: 'installed' | 'none' | 'foreign'
  /** The tool runs the clone core makes, in order. */
  tools?: PrepareToolReply[]
  /** The names `mkdtemp` hands out for the clone's partial directory. */
  suffixes?: string[]
  /** What the wineserver end answers (`killed`). Default true. */
  stopKilled?: boolean
  /** What the in-app notice push answers: a boolean, or a rejection. Default true. */
  publish?: boolean | 'reject'
  /** The 1-based calls of `getBridgeBottleSettings` that throw, if any. */
  throwOnSettingsCall?: number | number[]
  /** The built input dylib carries a character the env values drop (`:`): it is a candidate that is never injected. */
  unsafeInput?: boolean
  /** The overlay's trace root cannot be made (a file stands where `steam-bridge` should be), so an armed probe is unavailable. */
  blockTraceRoot?: boolean
  /** The built dylibs' folder is a file, so every read under it throws. */
  builtFolderIsFile?: boolean
  /** The built shim carries a character the env values refuse (`:`), so the tokens step fails with `env`. */
  unsafeShim?: boolean
  /** The runner registry refuses the overlay runner (the TypeScript's `setOverlayBridgeRunner` answering false). */
  refuseRegistration?: boolean
  /** The wine the settings carry when no CrossOver wine is found: `crossover` (default) or a plain `wine`. */
  wine?: 'crossover' | 'plain'
}

const LOG_NOISE = /^(overlayRunnerClone|runnerClone): /

/** The settings members the golden holds. */
function reduceSettings(settings: GameSettings): Record<string, unknown> {
  const wine = settings.wineVersion
  return {
    wineVersion: {
      bin: wine?.bin ?? '',
      name: wine?.name ?? '',
      type: wine?.type ?? '',
      ...(wine?.wineserver ? { wineserver: wine.wineserver } : {})
    },
    wineCrossoverBottle: settings.wineCrossoverBottle ?? '',
    winePrefix: settings.winePrefix ?? ''
  }
}

/** A runner of a kind, laid out as `isValidDrmRunner` requires. */
function runnerOf(
  home: string,
  kind: 'overlay' | 'drm',
  build: string
): DrmBridgeRunner {
  const dir = join(
    home,
    PREPARE_PATHS.appFolder,
    'steam-bridge',
    kind,
    'runners',
    `crossover-${build}`
  )
  const cx = join(dir, 'CrossOver')
  return {
    crossoverBuild: build,
    runnerDir: dir,
    cxRoot: cx,
    wrapperBin: join(cx, 'bin', 'wine'),
    wineloaderBin: join(cx, 'bin', 'wineloader'),
    wineserverBin: join(cx, 'bin', 'wineserver'),
    windowsDllDir: join(cx, 'lib', 'wine', 'x86_64-windows'),
    unixDllDir: join(cx, 'lib', 'wine', 'x86_64-unix')
  }
}

type PrepareCall = Record<string, unknown> & { kind: string }

/** The `RunTool` the recorder's `createRustRunTool` mock reads (a jest.mock factory cannot close over a rig). */
export const prepareToolHolder: { runTool?: RunTool } = {}

/** The world members of a spec: what the dylibs and the clone tree are. A prepare case's spec is a superset. */
export type OverlayWorldSpec = Pick<
  PrepareSpec,
  | 'steamDylibs'
  | 'shim'
  | 'inputDylib'
  | 'probeDylib'
  | 'clone'
  | 'blockTraceRoot'
  | 'builtFolderIsFile'
  | 'unsafeShim'
  | 'unsafeInput'
>

/**
 * Seeds the overlay's world under the fake HOME: Mac Steam's two dylibs, the built overlay dylibs, and the CrossOver tree (the
 * installed one a fresh clone is built from, or a cached overlay clone beside it). Returns the seed record and the built
 * dylibs' HOME-relative paths. The prepare recorder and the launch head's overlay-on cases share it.
 */
export function seedOverlayWorld(
  p: SteamBridgeOracleProfile,
  spec: OverlayWorldSpec
): { record: CloneSeedRecord; shimRel: string; inputRel: string } {
  const files: Record<string, string> = {}
  const dirs: string[] = []
  const place = (
    rel: string,
    kind: PrepareFile | undefined,
    text: string
  ): void => {
    const k = kind ?? 'file'
    if (k === 'file') files[rel] = text
    else if (k === 'dir') dirs.push(rel)
  }
  const steam = spec.steamDylibs ?? { loader: 'file', renderer: 'file' }
  place(`${PREPARE_PATHS.steamDir}/steamloader.dylib`, steam.loader, 'loader\n')
  place(
    `${PREPARE_PATHS.steamDir}/gameoverlayrenderer.dylib`,
    steam.renderer,
    'renderer\n'
  )
  const shimRel = spec.unsafeShim
    ? 'gamelib-built/overlay:shim.dylib'
    : PREPARE_PATHS.shim
  const inputRel = spec.unsafeInput
    ? 'gamelib-built/overlay:input.dylib'
    : PREPARE_PATHS.input
  if (spec.builtFolderIsFile) {
    files['gamelib-built'] = 'not a folder\n'
  } else {
    place(shimRel, spec.shim, 'shim\n')
    place(inputRel, spec.inputDylib, 'input\n')
    place(PREPARE_PATHS.probe, spec.probeDylib, 'probe\n')
  }
  if (spec.blockTraceRoot) {
    files[`${PREPARE_PATHS.appFolder}/steam-bridge`] = 'not a folder\n'
  }
  const tree =
    spec.clone === 'cached' ? cachedCloneSeed() : installedCloneSeed()
  const record = seedCloneTree(p, {
    ...tree,
    files: { ...(tree.files ?? {}), ...files },
    dirs: [...(tree.dirs ?? []), ...dirs]
  })
  return { record, shimRel, inputRel }
}

/**
 * Seeds only the dylibs the overlay's DRM route reads (97.2-06): Mac Steam's two (`steamloader.dylib`,
 * `gameoverlayrenderer.dylib`) and the three built ones. The DRM route builds no clone, so no CrossOver tree is seeded (a DRM
 * case seeds its own bottle). A dylib is `file` (the default) or `missing`. Returns the `seed.files` entry a golden holds and
 * the built dylibs' HOME-relative paths (for {@link overlayWorldPaths}).
 */
export function seedOverlayDylibs(
  p: SteamBridgeOracleProfile,
  spec: Pick<
    OverlayWorldSpec,
    'steamDylibs' | 'shim' | 'inputDylib' | 'probeDylib'
  >
): { files: Record<string, string>; shimRel: string; inputRel: string } {
  const files: Record<string, string> = {}
  const place = (
    rel: string,
    kind: PrepareFile | undefined,
    text: string
  ): void => {
    const k = kind ?? 'file'
    if (k === 'dir') throw new Error(`${rel}: a DRM overlay dylib is a file`)
    if (k === 'file') files[rel] = text
  }
  const steam = spec.steamDylibs ?? { loader: 'file', renderer: 'file' }
  place(`${PREPARE_PATHS.steamDir}/steamloader.dylib`, steam.loader, 'loader\n')
  place(
    `${PREPARE_PATHS.steamDir}/gameoverlayrenderer.dylib`,
    steam.renderer,
    'renderer\n'
  )
  place(PREPARE_PATHS.shim, spec.shim, 'shim\n')
  place(PREPARE_PATHS.input, spec.inputDylib, 'input\n')
  place(PREPARE_PATHS.probe, spec.probeDylib, 'probe\n')
  return {
    files: seedFiles(p, files),
    shimRel: PREPARE_PATHS.shim,
    inputRel: PREPARE_PATHS.input
  }
}

/** One tool run the overlay's clone core made, as a head golden holds it. */
export interface RecordedToolRun {
  argv: string[]
  timeoutMs: number | null
  reply: RunToolResult | { reject: string }
}

/**
 * The scripted tool runner of a launch head case (97.2-05): the replies a case scripts, taken in order, every run recorded
 * with its argv, its bound and the reply it was given. A run past the replies rejects, naming it (the case fails on it).
 * `install` makes it the runner the `createRustRunTool` mock of the test file reads.
 */
export function createToolScript(replies: readonly PrepareToolReply[]): {
  calls: RecordedToolRun[]
  install(): void
  remaining(): number
} {
  const queue = [...replies]
  const calls: RecordedToolRun[] = []
  const runTool: RunTool = (tool, args, opts) => {
    const argv = [tool, ...args]
    const next = queue.shift()
    if (next === undefined) {
      calls.push({
        argv,
        timeoutMs: opts.timeoutMs ?? null,
        reply: { reject: 'unscripted tool run' }
      })
      return Promise.reject(new Error(`unscripted tool run: ${argv.join(' ')}`))
    }
    const reply = typeof next === 'function' ? next(argv) : next
    calls.push({ argv, timeoutMs: opts.timeoutMs ?? null, reply })
    return Promise.resolve(reply)
  }
  return {
    calls,
    install: () => {
      prepareToolHolder.runTool = runTool
    },
    remaining: () => queue.length
  }
}

/** The installed CrossOver's `bin` directory in the fake HOME: what the engine's CrossOver locator answers in the world. */
export const overlayCrossoverBinDir = (home: string): string =>
  join(home, CX_BIN)

/** CrossOver's wine of the world (the fake HOME's, not the machine's `/Applications`), under `label`. */
export function overlayCrossoverWine(
  home: string,
  label: string
): { bin: string; name: string; type: 'crossover'; wineserver: string } {
  return {
    bin: join(home, CX_BIN, 'wine'),
    name: label,
    type: 'crossover',
    wineserver: join(home, CX_BIN, 'wineserver')
  }
}

/**
 * The app paths a launch head case runs over once the overlay's world is seeded: the head rig's, with the three built
 * overlay dylibs added (the rig's own paths hold none, and `headRig.ts` is not edited).
 */
export function overlayWorldPaths(
  p: SteamBridgeOracleProfile,
  world: { shimRel: string; inputRel: string }
): ReturnType<typeof createTestAppPaths> {
  return createTestAppPaths(p.userData, {
    userHome: p.home,
    appFolder: p.userData,
    gamesConfigPath: join(p.userData, 'GamesConfig'),
    builtOverlayShimPath: join(p.home, world.shimRel),
    builtOverlayInputPath: join(p.home, world.inputRel),
    builtOverlayInputProbePath: join(p.home, PREPARE_PATHS.probe)
  } as never)
}

/**
 * Runs the real `prepareTcpOverlay` for one case over the profile and returns what the golden holds: the `seed` members and
 * the recorded step.
 */
export async function runPrepareCase(
  p: SteamBridgeOracleProfile,
  spec: PrepareSpec,
  loggerMock: { logInfo: jest.Mock; logWarning: jest.Mock }
): Promise<{ seed: CloneSeedRecord; step: GoldenStep }> {
  const appId = spec.appId ?? PREPARE_APP
  const { record, shimRel, inputRel } = seedOverlayWorld(p, spec)
  const paths = createTestAppPaths(p.userData, {
    userHome: p.home,
    appFolder: p.userData,
    gamesConfigPath: join(p.userData, 'GamesConfig'),
    builtOverlayShimPath: join(p.home, shimRel),
    builtOverlayInputPath: join(p.home, inputRel),
    builtOverlayInputProbePath: join(p.home, PREPARE_PATHS.probe)
  } as never)
  // The policy's inputs are files of the fake HOME, seeded after the tree and recorded with it.
  if (spec.override === 'on' || spec.override === 'off') {
    Object.assign(record.files, seedOverlayOverride(p, appId, spec.override))
  } else if (spec.override === 'garbage') {
    const rel = relative(p.home, join(paths.gamesConfigPath, `${appId}.json`))
    const text = `${JSON.stringify({ [appId]: { steamOverlayOverride: 'maybe' } }, null, 2)}\n`
    Object.assign(record.files, seedFiles(p, { [rel]: text }))
  }
  if (spec.knownFixOff) {
    Object.assign(
      record.files,
      seedKnownFix(p, appId, { steamGameOverlay: 'off' })
    )
  }
  if (spec.policyThrows) {
    Object.defineProperty(paths, 'localFixesPath', {
      get: () => {
        throw new Error('scripted: the known-fix folder could not be read')
      }
    })
  }

  // ----- the recorded effects -----
  const logs: Array<{ level: string; line: string }> = []
  const calls: PrepareCall[] = []
  const push = (call: PrepareCall): PrepareCall => {
    call.logsBefore = logs.length
    calls.push(call)
    return call
  }
  const logTo = (level: string) => (message: unknown) => {
    const line = Array.isArray(message)
      ? message.map(String).join(' ')
      : String(message)
    if (!LOG_NOISE.test(line)) logs.push({ level, line })
  }
  loggerMock.logInfo.mockImplementation(logTo('info'))
  loggerMock.logWarning.mockImplementation(logTo('warn'))

  const toolQueue = [...(spec.tools ?? [])]
  const runTool: RunTool = (tool, args, opts) => {
    const argv = [tool, ...args]
    const call = push({ kind: 'tool', argv, timeoutMs: opts.timeoutMs ?? null })
    const next = toolQueue.shift()
    if (next === undefined) {
      call.reply = { reject: 'unscripted tool run' }
      return Promise.reject(new Error(`unscripted tool run: ${argv.join(' ')}`))
    }
    const reply = typeof next === 'function' ? next(argv) : next
    call.reply = reply
    return Promise.resolve(reply)
  }
  prepareToolHolder.runTool = runTool

  const binDirs = {
    installed: join(p.home, CX_BIN),
    foreign: join(p.home, 'Applications/Other/bin'),
    none: null
  }
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    if (channel === RUST_ENGINE_CX_RESOLVE_BIN_DIR) {
      const reply = binDirs[spec.cxBinDir ?? 'installed']
      push({ kind: 'cx-bin-dir', reply })
      return Promise.resolve(reply)
    }
    if (channel === RUST_STEAMBRIDGE_BOTTLE_STOP) {
      const killed = spec.stopKilled ?? true
      push({ kind: 'stop', request: args[0], killed })
      return Promise.resolve({ killed })
    }
    if (channel === RUST_ENGINE_STATE_PUBLISH_OVERLAY_NOTICE) {
      const call = push({ kind: 'publish-notice', request: args[0] })
      if (spec.publish === 'reject') {
        call.reply = { reject: 'scripted: the push was refused' }
        return Promise.reject(new Error('scripted: the push was refused'))
      }
      call.reply = spec.publish ?? true
      return Promise.resolve(spec.publish ?? true)
    }
    return Promise.reject(new Error(`unscripted rust channel: ${channel}`))
  }) as never

  const notifications = {
    show: (
      options: { title?: string; body?: string },
      callbacks?: { onShown?: (backend?: string) => void }
    ) => {
      push({
        kind: 'notify',
        title: options.title ?? '',
        body: options.body ?? ''
      })
      callbacks?.onShown?.('plugin')
    }
  }

  const plainWine = spec.wine === 'plain'
  const config = createTestGlobalConfig({
    wineVersion: plainWine
      ? {
          bin: '/fixed/wine/bin/wine',
          name: 'Wine (fixture)',
          type: 'wine'
        }
      : {
          bin: '/fixed/crossover/bin/wine',
          name: 'CrossOver (fixture)',
          type: 'crossover',
          wineserver: '/fixed/crossover/bin/wineserver'
        },
    enviromentOptions: []
  } as never)
  const stores = p.stores
  const realRuntime = createTestSteamLaunchRuntime()
  const launchRuntime = spec.refuseRegistration
    ? {
        ...realRuntime,
        drmRunners: {
          ...realRuntime.drmRunners,
          setOverlayBridgeRunner: () => false
        }
      }
    : realRuntime
  const deps = createTestManagerDeps({
    config,
    stores,
    paths,
    requestRustInvoke,
    notifications: notifications as never,
    steamBottle: {
      ...createTestSteamBottle({ stores, config, paths }),
      // The real lookup reads `/Applications` of the machine the case runs on; the world's CrossOver is the fake HOME's.
      resolveCrossoverWine: (label: string) =>
        plainWine
          ? undefined
          : {
              bin: join(p.home, CX_BIN, 'wine'),
              name: label,
              type: 'crossover' as const,
              wineserver: join(p.home, CX_BIN, 'wineserver')
            }
    },
    steamLaunchRuntime: launchRuntime,
    bridgeRuntime: createTestBridgeRuntime()
  })
  const handle = {
    appId,
    deps,
    getGameInfo: () => ({ title: 'Prepare Fixture' }),
    findGameInfo: () => undefined,
    restorePinEngine: () => Promise.resolve(null)
  } as unknown as SteamGameHandle

  // ----- the state the head hands in -----
  const selection: EngineSelection | null =
    spec.selection === undefined
      ? null
      : spec.selection.kind === 'crossover'
        ? {
            kind: 'crossover',
            reason: spec.selection.reason,
            crossoverBuild: PREPARE_BUILD,
            binDir: join(p.home, CX_BIN)
          }
        : {
            kind: 'pinned',
            pinId: 'wine-staging-pin',
            reason: spec.selection.reason,
            wineBin: '/fixed/pin/bin/wine',
            wineserverBin: '/fixed/pin/bin/wineserver',
            label: 'Wine Staging (fixture)',
            version: '9.0',
            dxvk: null
          }
  if (selection) engineSelectionView.apply(appId, selection)
  const runners = deps.steamLaunchRuntime.drmRunners
  if (spec.previous) {
    const prev = runnerOf(p.home, spec.previous.kind, spec.previous.build)
    if (spec.previous.kind === 'overlay') {
      runners.setOverlayBridgeRunner(appId, prev)
    } else {
      runners.setDrmBridgeRunner(appId, prev)
    }
  }
  const handed = getBridgeBottleSettings(deps, appId)
  const previous = runners.getDrmBridgeRunner(appId)
  // The head clears a non-DRM title's stale runner before the overlay's preparation runs.
  runners.clearDrmBridgeRunner(appId)
  const facts = bridgeBottleFacts(deps, appId)
  logs.length = 0

  const input = {
    appId,
    platform: p.platform,
    overlayOff: spec.overlayOff === true,
    override: spec.override ?? null,
    knownFixOff: spec.knownFixOff === true,
    policyThrows: spec.policyThrows === true,
    selection: selection
      ? {
          nonCrossover: selection.kind !== 'crossover',
          reason: selection.reason
        }
      : null,
    previousRunner: previous
      ? { kind: previous.kind, runner: previous.runner }
      : null,
    settings: reduceSettings(handed),
    facts,
    env: {
      inputFix: spec.env?.inputFix ?? null,
      probe: spec.env?.probe ?? null,
      experiment: spec.env?.experiment ?? null
    },
    refuseRegistration: spec.refuseRegistration === true,
    paths: {
      shim: shimRel,
      input: inputRel,
      probe: PREPARE_PATHS.probe
    },
    suffixes: spec.suffixes ?? ['AbC123']
  }

  // ----- the run -----
  const names = [...(spec.suffixes ?? ['AbC123'])]
  const mkdtemp = jest.spyOn(fsp, 'mkdtemp').mockImplementation((async (
    prefix: string
  ) => {
    const dir = `${prefix}${names.shift() ?? 'ZzZzZz'}`
    await fsp.mkdir(dir, { mode: 0o700 })
    return dir
  }) as unknown as typeof fsp.mkdtemp)
  let settingsCalls = 0
  const realRead = bridgeBottleModule.getBridgeBottleSettings
  const settingsSpy = jest
    .spyOn(bridgeBottleModule, 'getBridgeBottleSettings')
    .mockImplementation((...args) => {
      settingsCalls += 1
      if ([spec.throwOnSettingsCall ?? []].flat().includes(settingsCalls)) {
        push({ kind: 'bridge-settings', threw: true })
        throw new Error('scripted: the bridge settings could not be read')
      }
      const got = realRead(...args)
      push({ kind: 'bridge-settings', result: reduceSettings(got) })
      return got
    })
  // `process.platform` is read directly by the policy and the CrossOver detect; `jest.replaceProperty` cannot restore it.
  const platformWas = Object.getOwnPropertyDescriptor(process, 'platform')
  Object.defineProperty(process, 'platform', {
    value: p.platform,
    configurable: true
  })
  const saved = {
    fix: process.env.GAMELIB_OVERLAY_INPUT_FIX,
    probe: process.env.GAMELIB_OVERLAY_INPUT_PROBE,
    experiment: process.env.GAMELIB_OVERLAY_RELEASE_EXPERIMENT
  }
  const setEnv = (key: string, value: string | undefined): void => {
    if (value === undefined) delete process.env[key]
    else process.env[key] = value
  }
  setEnv('GAMELIB_OVERLAY_INPUT_FIX', spec.env?.inputFix)
  setEnv('GAMELIB_OVERLAY_INPUT_PROBE', spec.env?.probe)
  setEnv('GAMELIB_OVERLAY_RELEASE_EXPERIMENT', spec.env?.experiment)
  let answer: Awaited<ReturnType<typeof prepareTcpOverlay>>
  try {
    answer = await prepareTcpOverlay(handle, handed, previous, {
      overlayOff: spec.overlayOff === true
    })
  } finally {
    if (platformWas) Object.defineProperty(process, 'platform', platformWas)
    settingsSpy.mockRestore()
    mkdtemp.mockRestore()
    setEnv('GAMELIB_OVERLAY_INPUT_FIX', saved.fix)
    setEnv('GAMELIB_OVERLAY_INPUT_PROBE', saved.probe)
    setEnv('GAMELIB_OVERLAY_RELEASE_EXPERIMENT', saved.experiment)
  }
  if (toolQueue.length > 0) {
    throw new Error(`${toolQueue.length} scripted tool repl(ies) never taken`)
  }

  const entry = runners.getDrmBridgeRunner(appId)
  const registry = entry
    ? {
        kind: entry.kind,
        wineVersion: reduceSettings(getBridgeBottleSettings(deps, appId))
          .wineVersion
      }
    : null
  engineSelectionView.reset()
  const step = recordStep(p, 'prepare_tcp', input, {
    settings: reduceSettings(answer.settings),
    overlayLaunch: answer.overlayLaunch ?? null,
    calls,
    logs,
    registry
  })
  return { seed: record, step }
}

/** What one direct `overlayInputArg` case scripts. */
export interface InputArgSpec {
  route: 'tcp-clone' | 'env' | 'drm'
  /** The three overlay variables of the process's environment. */
  env?: { inputFix?: string; probe?: string; experiment?: string }
  /** The built input dylib. Default present. */
  inputDylib?: PrepareFile
  /** The dev probe's dylib. Default present. */
  probeDylib?: PrepareFile
}

/**
 * Runs the real `overlayInputArg` (`launchOverlay.ts`) for one route over the profile: the route-scoped input dylib, the
 * one function whose DRM route no `prepareTcpOverlay` case reaches. Records `{ candidate, logs }`: the dylib it answered
 * (HOME-relative, or `null`) and every line it logged.
 */
export function runInputArgCase(
  p: SteamBridgeOracleProfile,
  spec: InputArgSpec,
  loggerMock: { logInfo: jest.Mock; logWarning: jest.Mock }
): { seed: CloneSeedRecord; step: GoldenStep } {
  const appId = PREPARE_APP
  const files: Record<string, string> = {}
  const dirs: string[] = []
  const place = (rel: string, kind: PrepareFile | undefined, text: string) => {
    const k = kind ?? 'file'
    if (k === 'file') files[rel] = text
    else if (k === 'dir') dirs.push(rel)
  }
  place(PREPARE_PATHS.input, spec.inputDylib, 'input\n')
  place(PREPARE_PATHS.probe, spec.probeDylib, 'probe\n')
  const record = seedCloneTree(p, {
    files,
    dirs: [PREPARE_PATHS.appFolder, ...dirs]
  })
  const logs: Array<{ level: string; line: string }> = []
  const logTo = (level: string) => (message: unknown) => {
    logs.push({ level, line: String(message) })
  }
  loggerMock.logInfo.mockImplementation(logTo('info'))
  loggerMock.logWarning.mockImplementation(logTo('warn'))
  const handle = {
    appId,
    deps: {
      paths: {
        builtOverlayInputPath: join(p.home, PREPARE_PATHS.input),
        builtOverlayInputProbePath: join(p.home, PREPARE_PATHS.probe)
      }
    }
  } as unknown as SteamGameHandle
  const saved = {
    fix: process.env.GAMELIB_OVERLAY_INPUT_FIX,
    probe: process.env.GAMELIB_OVERLAY_INPUT_PROBE,
    experiment: process.env.GAMELIB_OVERLAY_RELEASE_EXPERIMENT
  }
  const setEnv = (key: string, value: string | undefined): void => {
    if (value === undefined) delete process.env[key]
    else process.env[key] = value
  }
  setEnv('GAMELIB_OVERLAY_INPUT_FIX', spec.env?.inputFix)
  setEnv('GAMELIB_OVERLAY_INPUT_PROBE', spec.env?.probe)
  setEnv('GAMELIB_OVERLAY_RELEASE_EXPERIMENT', spec.env?.experiment)
  let arg: ReturnType<typeof overlayInputArg>
  try {
    arg = overlayInputArg(handle, spec.route)
  } finally {
    setEnv('GAMELIB_OVERLAY_INPUT_FIX', saved.fix)
    setEnv('GAMELIB_OVERLAY_INPUT_PROBE', saved.probe)
    setEnv('GAMELIB_OVERLAY_RELEASE_EXPERIMENT', saved.experiment)
  }
  const step = recordStep(
    p,
    'overlay_input_arg',
    {
      appId,
      route: spec.route,
      env: {
        inputFix: spec.env?.inputFix ?? null,
        probe: spec.env?.probe ?? null,
        experiment: spec.env?.experiment ?? null
      },
      paths: {
        shim: PREPARE_PATHS.shim,
        input: PREPARE_PATHS.input,
        probe: PREPARE_PATHS.probe
      }
    },
    {
      candidate: 'inputModulePath' in arg ? arg.inputModulePath : null,
      logs
    }
  )
  return { seed: record, step }
}

/** What one direct `prepareOverlayTokens` case scripts (97.2-06): the DRM route's token function, no head around it. */
export interface TokensSpec {
  /** Mac Steam's two dylibs. Default present. */
  steamDylibs?: { loader: PrepareFile; renderer: PrepareFile }
  /** The built shim. Default present. */
  shim?: PrepareFile
  /** Hand the function the input dylib's path (the route-scoped fix). */
  inputModule?: boolean
  /** Hand the function a dev probe (the experiment when one is picked). */
  probe?: { experiment?: string }
}

/** The probe's log, HOME-relative (`overlayProbeArg`'s trace root and file name shape). */
const TOKENS_PROBE_LOG = `${PREPARE_PATHS.appFolder}/steam-bridge/overlay/trace/input-probe-${PREPARE_APP}-1.log`

/**
 * Runs the real `prepareOverlayTokens` (`overlayLaunch.ts`) for one case over the profile: the inputs, then the `CX_ENV`
 * tokens. It is the one function the DRM route calls that no `prepareTcpOverlay` case reaches. Records the answer
 * (`{ status: 'ok', tokens }` or `{ status: 'error', step, cause }`).
 */
export async function runTokensCase(
  p: SteamBridgeOracleProfile,
  spec: TokensSpec
): Promise<{ seed: CloneSeedRecord; step: GoldenStep }> {
  const appId = PREPARE_APP
  const files: Record<string, string> = {}
  const place = (rel: string, kind: PrepareFile | undefined, text: string) => {
    if ((kind ?? 'file') === 'file') files[rel] = text
  }
  const steam = spec.steamDylibs ?? { loader: 'file', renderer: 'file' }
  place(`${PREPARE_PATHS.steamDir}/steamloader.dylib`, steam.loader, 'loader\n')
  place(
    `${PREPARE_PATHS.steamDir}/gameoverlayrenderer.dylib`,
    steam.renderer,
    'renderer\n'
  )
  place(PREPARE_PATHS.shim, spec.shim, 'shim\n')
  place(PREPARE_PATHS.input, undefined, 'input\n')
  place(PREPARE_PATHS.probe, undefined, 'probe\n')
  const record = seedCloneTree(p, { files, dirs: [PREPARE_PATHS.appFolder] })
  const answer = await prepareOverlayTokens({
    appId,
    shimPath: join(p.home, PREPARE_PATHS.shim),
    steamBinDir: join(p.home, PREPARE_PATHS.steamDir),
    ...(spec.inputModule
      ? { inputModulePath: join(p.home, PREPARE_PATHS.input) }
      : {}),
    ...(spec.probe
      ? {
          probe: {
            dylibPath: join(p.home, PREPARE_PATHS.probe),
            logPath: join(p.home, TOKENS_PROBE_LOG),
            ...(spec.probe.experiment !== undefined
              ? { experiment: spec.probe.experiment }
              : {})
          }
        }
      : {})
  })
  const step = recordStep(
    p,
    'overlay_tokens',
    {
      appId,
      inputModule: spec.inputModule === true,
      probe: spec.probe ? { experiment: spec.probe.experiment ?? null } : null,
      paths: {
        shim: PREPARE_PATHS.shim,
        input: PREPARE_PATHS.input,
        probe: PREPARE_PATHS.probe,
        probeLog: TOKENS_PROBE_LOG,
        steamDir: PREPARE_PATHS.steamDir
      }
    },
    { answer }
  )
  return { seed: record, step }
}
