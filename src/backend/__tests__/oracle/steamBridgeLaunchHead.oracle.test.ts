/**
 * The bridged Play's launch head oracle (Phase 97-01): the `launch_head` golden family the 97 Rust head (`head::run`, 97-10)
 * and its engine (97-09) are held to (record before port, 95 D-03). It drives the real `launchBridgeGame` (the G26 gate,
 * `launchBridgeGameBody` and `fireBridgeWineLaunch`) over a fake HOME that holds the app's per-game bridge bottle
 * (`GameLibSteamBridge-<appId>`), and `launchBridgeWithoutSteam` for the without-Steam route Rust hands over.
 *
 * What a step records, in order within each list (T-97-01: nothing real runs, no wine, no CrossOver, no helper, no Steam;
 * every rustInvoke is scripted and the harness rejects an unscripted channel by name):
 * - `rust`: every rustInvoke the head made, `{ channel, args, reply }`, in call order. The settle cancel, the running-set
 *   report, the exe resolve, the engine decision, the shim placement and the verdict reads are all here.
 * - `launchInput`: the exact `steambridge_launch` payload (the `LaunchInput` the Rust head must build), or `null` when the
 *   head never reached the op. It is the same value as the `steambridge_launch` entry's args in `rust`, lifted so a replay
 *   reads it without searching.
 * - `emits` (the frames the head sent, dialogs included: `showDialog` with an ack id counted `ack-N`), `notifies` (the
 *   toasts), `windowRaises` (the main-window raises), `wineCommands` (the known-fix verbs and registry writes the head ran
 *   itself; the launch's own wine spawn is the op's), `drmSetups` (the input the DRM-mode setup was handed, 97.1's) and
 *   `logs` (every `backend/logger` line, in call order).
 * - `files.created` / `files.removed`, and `seed` (the bottle files, the overlay choice, the fix files, the stores), so a
 *   Rust replay seeds its ports from the golden alone.
 *
 * The overlay was 97.2's to record and port (D-13): every case but the `overlay-on-*` ones seeds the per-title
 * `steamOverlayOverride: 'off'`, so `prepareTcpOverlay` prepares no overlay clone and the payload's `arms.overlay` is
 * false. An `overlay-on-*` case (97.2-05) seeds the overlay's world (`overlayRig.ts`: Mac Steam's dylibs, the built dylibs,
 * the CrossOver tree and its cached clone) and the choice `on`; the clone core's tool runs are scripted by the case and the
 * step's `result.overlayTools` holds them (argv, bound, reply), in order, beside the `rust` channels the preparation made.
 * The connectivity reading is the case's own (`backend/connectivityNow` is mocked, so no DNS lookup runs).
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { dirname, join } from 'path'
import { launchBridgeGame } from 'backend/storeManagers/steam/gameBridgeLaunchGate'
import { launchBridgeWithoutSteam } from 'backend/storeManagers/steam/bridge/directLaunchBridge'
import type { BridgeLaunchOptions } from 'backend/storeManagers/steam/gameBridgeLaunch'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { logError, logInfo, logWarning } from 'backend/logger'
import { checkConnectivityNow } from 'backend/connectivityNow'
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles as seedProfileFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  createToolScript,
  overlayCrossoverBinDir,
  overlayCrossoverWine,
  overlayWorldPaths,
  prepareTools,
  seedOverlayWorld,
  type OverlayWorldSpec,
  type PrepareToolReply
} from 'backend/testUtils/steamBridgeOracle/overlayRig'
import {
  RUST_ENGINE_CX_RESOLVE_BIN_DIR,
  RUST_ENGINE_STATE_PUBLISH_OVERLAY_NOTICE
} from 'common/types/sidecarTransport'
import {
  HEAD_APP,
  createHeadRig,
  headExePath,
  scriptHeadScans,
  seedBridgeVerdictStore,
  seedDirectLaunchVerdict,
  seedGameEnv,
  seedHeadBottle,
  seedKnownFix,
  seedKnownFixProfile,
  seedOverlayOverride,
  type HeadBottleOptions,
  type HeadScript
} from 'backend/testUtils/steamBridgeOracle/headRig'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

jest.mock('backend/connectivityNow', () => ({
  checkConnectivityNow: jest.fn()
}))

// The tool runner `prepareTcpOverlay` builds from its deps is the rig's scripted one (the production one is a rust invoke
// whose cancel id is random, which a golden cannot hold). Only an `overlay-on-*` case installs one.
jest.mock('backend/storeManagers/steam/engine/rustRunTool', () => ({
  createRustRunTool:
    () =>
    (...args: unknown[]) =>
      (
        jest.requireActual(
          'backend/testUtils/steamBridgeOracle/overlayRig'
        ) as typeof import('backend/testUtils/steamBridgeOracle/overlayRig')
      ).prepareToolHolder.runTool!(
        ...(args as Parameters<
          NonNullable<
            typeof import('backend/testUtils/steamBridgeOracle/overlayRig').prepareToolHolder.runTool
          >
        >)
      )
}))

const FAMILY = 'launch_head'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const LAUNCH_HEAD_FLOOR = 56

/** The flight Rust adopted for a without-Steam route, and the one its Steam fallback hands back (32 lowercase hex). */
const FLIGHT_ADOPTED = 'f1'.repeat(16)
const FLIGHT_HANDED_BACK = 'f2'.repeat(16)

const OTHER_SESSION_SWITCH = 'GAMELIB_STEAM_OTHER_SESSION_CHECK'

/** What a case's scripted replies are built from: the app's exe, the shim beside it and the profile root. */
interface CaseContext {
  exePath: string
  shimPath: string
  appId: string
  home: string
}

/** One thing a case does with the head. */
type HeadCall =
  | { op: 'play'; opts?: BridgeLaunchOptions }
  /** Two Plays of the same app before the first settles: the second joins the first (G26). */
  | { op: 'playTwice' }
  /** The `bridge-without-steam` route Rust hands the TS head, over the case's `directVerdict`. */
  | { op: 'withoutSteamRoute'; once: boolean }

/** The scripted "Launch without Steam" verdict: its cache record, so no probe runs. */
type DirectVerdict = Parameters<typeof seedDirectLaunchVerdict>[2]['verdict']

interface HeadCase {
  id: string
  tag: GateTag
  script?: HeadScript
  bottle?: HeadBottleOptions
  /** Leave the bottle tree out: the head finds no bridge bottle on disk. */
  noBottle?: boolean
  /** Files under the fake HOME outside the bottle (path relative to `<HOME>`, content). */
  extraFiles?: Record<string, string>
  /** The title's local tier-2 known-fix profile: its `shimFeatures` become `fix.` lines in the helper payload. */
  knownFixProfile?: Record<string, unknown>
  /** The title's local tier-1 known fix: its env, launch arguments, verbs and exe override reach the payload. */
  knownFix?: Record<string, unknown>
  /** The title's per-game env (Settings > Advanced > Environment variables). */
  gameEnv?: Array<{ key: string; value: string }>
  /** The persisted `bridge` verdict of the app's Steam metadata entry. */
  bridgeVerdict?: (ctx: CaseContext) => Record<string, unknown>
  /** The cached "Launch without Steam" verdict (stored for the app, so the verdict reads it instead of probing). */
  directVerdict?: DirectVerdict
  /** What the head does, in order. Default one plain Play. */
  calls?: HeadCall[]
  /** Rust channel replies, by name: a value, or a function of the request args (it may throw). Win over the defaults. */
  rust?: (ctx: CaseContext) => Record<string, unknown>
  /** The Steam overlay on for the title (97.2-05): the world it runs in and the tool runs of its clone core. */
  overlay?: HeadOverlay
}

/** What an `overlay-on-*` case scripts of the overlay's world. */
interface HeadOverlay {
  /** The title's stored choice. Default `on`; `none` stores no choice (the policy then reads the known fix and the default). */
  override?: 'on' | 'off' | 'none'
  /** The dylibs and the clone tree. Default a cached overlay clone, every dylib present. */
  world?: OverlayWorldSpec
  /** The clone core's tool runs, in order. Default the cached clone's: the CrossOver detect, then the verify's two dumps. */
  tools?: PrepareToolReply[]
}

/** The tool runs of a cached overlay clone: the CrossOver detect, then the verify's two loader dumps. */
const CACHED_CLONE_TOOLS: PrepareToolReply[] = [
  prepareTools.detect(),
  ...prepareTools.verify()
]

const ID = (name: string): string => `launch_head--${name}`

/** A scan verdict as the placement persists it: a clean 32-bit title, nothing stubbed. */
const CLEAN_VERDICT = {
  status: 'clean',
  arch: 'x86',
  missingSymbols: [],
  interfaceVersions: {},
  stubbedInterfaces: [],
  shimExportSetVersion: '53858936e3f3',
  scannedAt: '2026-11-29T12:00:00.000Z'
}

/** A fresh placement that carries a verdict with an interface-version pool the helper payload must hand to the shim. */
const PLACED_WITH_VERDICT = (shimPath: string) => ({
  status: 'placed',
  shimPath,
  verdict: {
    ...CLEAN_VERDICT,
    interfaceVersions: {
      SteamUser: 'SteamUser019',
      SteamUtils: 'SteamUtils008'
    }
  },
  exeArch: 'x86',
  drmWrapper: 'none',
  drm: null
})

const CROSSOVER_SELECTION = {
  kind: 'crossover',
  reason: 'cx-healthy',
  crossoverBuild: '24.0.2',
  binDir: '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'
}

/** The engine decision of a healthy CrossOver install with no stored override. */
const CROSSOVER_DECISION = {
  kind: 'use',
  selection: CROSSOVER_SELECTION,
  preflight: {
    kind: 'healthy',
    binDir: CROSSOVER_SELECTION.binDir,
    build: '24.0.2',
    trialDaysRemaining: null
  },
  pin: null,
  needsDownload: false,
  override: 'automatic',
  logLines: ['engine=crossover 24.0.2']
}

/** The placement of a shim that was already in place (no verdict, nothing to persist). */
const PLACED_ALREADY = (shimPath: string) => ({
  status: 'already-placed',
  shimPath,
  drmWrapper: 'none',
  drm: null,
  exeArch: 'x86'
})

/** The placement of a title that imports nothing from `steam_api(64).dll`: the launch goes direct. */
const NO_STEAM_API = {
  status: 'no-steam-api',
  verdict: CLEAN_VERDICT,
  exeArch: 'x86',
  drmWrapper: 'none',
  drm: null
}

/** The placement of a title whose coverage gaps withhold the shim: the launch goes direct. */
const WITHHELD = {
  status: 'withheld',
  restored: [],
  verdict: {
    ...CLEAN_VERDICT,
    status: 'miss',
    missingSymbols: ['SteamFriends016'],
    stubbedInterfaces: ['SteamFriends']
  },
  exeArch: 'x86',
  drmWrapper: 'none',
  drm: null
}

/** A Steam CEG title: the placement carries the markers, the head refuses it. */
const CEG_PLACEMENT = (shimPath: string) => ({
  ...PLACED_ALREADY(shimPath),
  drm: { kind: 'ceg', markers: ['STEAM_SPLIT_GUID'] }
})

/** The op's answer for a game that started. */
const LAUNCH_STARTED = { started: true, generation: 1, helper: 'ready' }

/** Throws, so a scripted channel rejects. */
const rejects = (message: string) => (): never => {
  throw new Error(message)
}

/** An exe whose text carries a SteamStub `.bind` section and no CEG marker: the DRM-mode arm. */
const BIND_EXE = 'MZ launch fixture exe .bind\n'

/** Where the built-in engine's binaries live under the fake HOME: the selection is refused unless both exist on disk. */
const BUILTIN_ENGINE_REL =
  'Library/Application Support/GameLib/engines/wine-staging'

/** The built-in engine's two binaries as seeded files (text: nothing runs them). */
const BUILTIN_ENGINE_FILES = {
  [`${BUILTIN_ENGINE_REL}/bin/wine`]: 'wine fixture\n',
  [`${BUILTIN_ENGINE_REL}/bin/wineserver`]: 'wineserver fixture\n'
}

/**
 * The engine decision when CrossOver is missing and the pinned built-in engine (Wine-Staging) is installed under `home`:
 * the fallback engine the 87 owed check 56b-1 launches on.
 */
const builtinDecision = (
  home: string,
  reason: 'cx-missing' | 'cx-expired' | 'override' = 'cx-missing'
) => ({
  kind: 'use',
  selection: {
    kind: 'pinned',
    pinId: 'wine-staging-fixture',
    reason,
    wineBin: join(home, BUILTIN_ENGINE_REL, 'bin', 'wine'),
    wineserverBin: join(home, BUILTIN_ENGINE_REL, 'bin', 'wineserver'),
    label: 'Wine-Staging (fixture)',
    version: '11.0',
    dxvk: { dir: join(home, BUILTIN_ENGINE_REL, 'dxvk'), version: '2.5.3' }
  },
  preflight: { kind: 'missing' },
  pin: null,
  needsDownload: false,
  override: reason === 'override' ? 'pinned:wine-staging-fixture' : 'automatic',
  logLines: ['engine=wine-staging 11.0 (CrossOver missing)']
})

/** The direct-launch verdict of a plain title: it applies, with one launch argument. */
const DIRECT_APPLIES: DirectVerdict = {
  applies: true,
  kind: 'bridge',
  warning: 'none',
  launch: { args: ['-windowed'] }
}

/** A direct-launch verdict that does not apply: a Steam DRM title. */
const DIRECT_STEAM_DRM: DirectVerdict = { applies: false, reason: 'steam-drm' }

const CASES: HeadCase[] = [
  // ---- the tracer: one TCP Play from the settle cancel to the launch op's payload ----
  {
    id: ID('tcp-plain-plays'),
    tag: 'launch-verified-relaunch'
  },
  // ---- the overlay on (97.2-05): the TCP clone, through the production overlay seam ----
  {
    // CrossOver, a cached overlay clone: the op's input carries the clone runner and the CX_ENV tokens, and the overlay's wine
    // log is made under the trace root.
    id: ID('overlay-on-tcp-clone'),
    tag: 'overlay-launch',
    overlay: {}
  },
  {
    // The player's own `CX_ENV` stays first: the overlay's tokens are appended after it (one entry, moved last).
    id: ID('overlay-on-tcp-clone-appends-to-the-users-cx-env'),
    tag: 'overlay-launch',
    gameEnv: [
      { key: 'FOO', value: 'bar' },
      { key: 'CX_ENV', value: 'WINEDEBUG=-all' }
    ],
    overlay: {}
  },
  {
    // A built-in engine picked because CrossOver's trial expired: the overlay goes in as environment variables (D-07), the
    // engine pre-flight's probe left a stock wineserver up (so it is stopped), and the engine's own runner stands.
    id: ID('overlay-on-fallback-env'),
    tag: 'overlay-launch',
    extraFiles: BUILTIN_ENGINE_FILES,
    overlay: { tools: [] },
    rust: (ctx) => ({
      engine_decide_launch: builtinDecision(ctx.home, 'cx-expired'),
      engine_preflight_crossover: { kind: 'expired' }
    })
  },
  {
    // The overlay's variables replace the player's own of the same name, and the player's `DYLD_INSERT_LIBRARIES` is kept
    // after ours (the shim stays first).
    id: ID('overlay-on-fallback-env-keeps-the-users-dyld'),
    tag: 'overlay-launch',
    extraFiles: BUILTIN_ENGINE_FILES,
    gameEnv: [
      { key: 'SteamAppId', value: '1' },
      { key: 'DYLD_INSERT_LIBRARIES', value: '"/opt/user/lib.dylib"' }
    ],
    overlay: { tools: [] },
    rust: (ctx) => ({
      engine_decide_launch: builtinDecision(ctx.home, 'cx-expired'),
      engine_preflight_crossover: { kind: 'expired' }
    })
  },
  {
    // The same on an engine the user chose: an override is decided before any probe, so there is no stock server to stop.
    id: ID('overlay-on-fallback-env-override-no-stock-stop'),
    tag: 'overlay-launch',
    extraFiles: BUILTIN_ENGINE_FILES,
    overlay: { tools: [] },
    rust: (ctx) => ({
      engine_decide_launch: builtinDecision(ctx.home, 'override'),
      engine_preflight_crossover: { kind: 'healthy' }
    })
  },
  {
    // The built overlay shim is not there: the overlay fails open (a notice, an in-app push, a toast) and the launch goes on
    // on stock CrossOver with no overlay and no wine log.
    id: ID('overlay-on-shim-missing'),
    tag: 'overlay-launch',
    overlay: { tools: [], world: { shim: 'missing' } }
  },
  {
    // A known fix that turns the overlay off, with no stored choice: the policy answers off (source known-fix), nothing is
    // prepared, and the stock server the probe left up is still stopped.
    id: ID('overlay-on-known-fix-turns-it-off'),
    tag: 'none',
    knownFix: { steamGameOverlay: 'off' },
    overlay: { override: 'none', tools: [] }
  },
  // ---- the exe is not resolved ----
  {
    id: ID('exe-not-resolved'),
    tag: 'none',
    noBottle: true,
    rust: () => ({ steambridge_resolve_launch_exe: { exe: null } })
  },
  {
    id: ID('exe-not-resolved-when-the-resolver-rejects'),
    tag: 'none',
    noBottle: true,
    rust: () => ({
      steambridge_resolve_launch_exe: rejects('steambridge:not-ready scripted')
    })
  },
  // ---- the bottle or the exe is not on disk ----
  {
    id: ID('bridge-not-installed'),
    tag: 'none',
    noBottle: true,
    rust: (ctx) => ({ steambridge_resolve_launch_exe: { exe: ctx.exePath } })
  },
  {
    id: ID('bridge-not-installed-exe-gone'),
    tag: 'none',
    bottle: { omitExe: true }
  },
  // ---- the shim cannot be placed ----
  {
    id: ID('win64-no-shim'),
    tag: 'none',
    rust: () => ({
      steambridge_place_shim: { status: 'shim-not-built', arch: 'x64' }
    })
  },
  {
    id: ID('shim-not-built-x86-reads-as-refresh-failed'),
    tag: 'none',
    rust: () => ({
      steambridge_place_shim: { status: 'shim-not-built', arch: 'x86' }
    })
  },
  {
    id: ID('shim-refresh-failed'),
    tag: 'none',
    rust: () => ({
      steambridge_place_shim: {
        status: 'error',
        error: 'could not write the shim'
      }
    })
  },
  {
    id: ID('shim-reply-malformed-reads-as-refresh-failed'),
    tag: 'none',
    rust: () => ({ steambridge_place_shim: { status: 'whatever' } })
  },
  // ---- Steam CEG ----
  {
    id: ID('ceg-refused'),
    tag: 'ceg-dead-end',
    rust: (ctx) => ({ steambridge_place_shim: CEG_PLACEMENT(ctx.shimPath) })
  },
  {
    id: ID('ceg-user-forced-bridge-proceeds'),
    tag: 'none',
    bridgeVerdict: () => ({ userRoute: 'bridge' }),
    rust: (ctx) => ({ steambridge_place_shim: CEG_PLACEMENT(ctx.shimPath) })
  },
  // ---- direct launches: no helper in the payload ----
  {
    id: ID('no-steam-api-direct'),
    tag: 'none',
    rust: () => ({ steambridge_place_shim: NO_STEAM_API })
  },
  {
    id: ID('withheld-direct'),
    tag: 'none',
    rust: () => ({ steambridge_place_shim: WITHHELD })
  },
  // ---- the verdict the placement carries, and the one the head already holds ----
  {
    // The fresh verdict is written to the app's stored bridge record, and its interface versions ride in the payload.
    id: ID('placed-persists-scan-verdict'),
    tag: 'none',
    rust: (ctx) => ({
      steambridge_place_shim: PLACED_WITH_VERDICT(ctx.shimPath)
    })
  },
  {
    // A coverage miss no longer aborts the launch: the shim was placed anyway, once per arch, and the op gets every path.
    id: ID('placed-miss-launches-with-every-shim-path'),
    tag: 'none',
    rust: (ctx) => ({
      steambridge_place_shim: {
        status: 'placed-miss',
        shimPaths: [
          ctx.shimPath,
          ctx.shimPath.replace('steam_api.dll', 'steam_api64.dll')
        ],
        verdict: {
          ...CLEAN_VERDICT,
          status: 'miss',
          missingSymbols: ['SteamFriends016'],
          interfaceVersions: { SteamFriends: 'SteamFriends016' }
        },
        exeArch: 'x86',
        drmWrapper: 'none',
        drm: null
      }
    })
  },
  {
    // No verdict comes back, so the stored scan's pool (and its fingerprints, which the place request carries) is the
    // only source of the payload's interface versions.
    id: ID('already-placed-reuses-persisted-versions'),
    tag: 'none',
    bridgeVerdict: () => ({
      scan: {
        ...CLEAN_VERDICT,
        interfaceVersions: { SteamUser: 'SteamUser019' },
        originalFingerprints: {
          'steam_api.dll.gamelib-orig': { size: 1024, sha1: 'a'.repeat(40) }
        }
      }
    }),
    rust: (ctx) => ({ steambridge_place_shim: PLACED_ALREADY(ctx.shimPath) })
  },
  {
    // A stored scan that says SteamStub, a fresh placement that says none and carries no verdict: the stored scan is
    // rewritten without its drmWrapper.
    id: ID('stale-steamstub-cleared'),
    tag: 'none',
    bridgeVerdict: () => ({
      scan: { ...CLEAN_VERDICT, drmWrapper: 'steamstub' }
    }),
    rust: (ctx) => ({ steambridge_place_shim: PLACED_ALREADY(ctx.shimPath) })
  },
  // ---- the in-flight join and the head's answers when the op does not start ----
  {
    id: ID('in-flight-join'),
    tag: 'none',
    calls: [{ op: 'playTwice' }]
  },
  {
    id: ID('op-not-started'),
    tag: 'none',
    rust: () => ({ steambridge_launch: { started: false } })
  },
  {
    // A rejected op narrows to "not started" and says nothing: no setup frame, no failed mark (the head's own catch is
    // for a head step that throws, the next case).
    id: ID('op-rejects'),
    tag: 'none',
    rust: () => ({
      steambridge_launch: rejects('steambridge_launch:bad-args scripted')
    })
  },
  {
    id: ID('head-step-throws-reports-launch-failed'),
    tag: 'none',
    script: { factsReadThrows: true }
  },
  // ---- DRM mode (97.1's): only that the arm was taken and what it was handed ----
  {
    id: ID('drm-arm-taken'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    script: {
      drmSetup: {
        status: 'error',
        step: 'component-missing',
        cause: 'scripted: the DRM-mode setup is 97.1'
      }
    }
  },
  // ---- without Steam: the route Rust hands the head ----
  {
    id: ID('without-steam-applies'),
    tag: 'none',
    directVerdict: DIRECT_APPLIES,
    calls: [{ op: 'withoutSteamRoute', once: false }]
  },
  {
    // The cached verdict says it applies, but the exe carries `.bind`: the launch itself finds the DRM late.
    id: ID('without-steam-late-drm-falls-back'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    directVerdict: DIRECT_APPLIES,
    rust: () => ({ steamlaunch_play: true }),
    calls: [{ op: 'withoutSteamRoute', once: false }]
  },
  {
    id: ID('without-steam-once-does-not-qualify'),
    tag: 'none',
    directVerdict: DIRECT_STEAM_DRM,
    calls: [{ op: 'withoutSteamRoute', once: true }]
  },
  {
    id: ID('without-steam-verdict-does-not-apply-uses-steam'),
    tag: 'none',
    directVerdict: DIRECT_STEAM_DRM,
    rust: () => ({ steamlaunch_play: true }),
    calls: [{ op: 'withoutSteamRoute', once: false }]
  },
  {
    // The Steam launch answers with a flight handed back to the TS bridge branch: `runRoute` takes it.
    id: ID('without-steam-fallback-hands-back-a-route'),
    tag: 'none',
    directVerdict: DIRECT_STEAM_DRM,
    rust: () => ({
      steamlaunch_play: {
        route: {
          kind: 'bridge',
          bottle: 'GameLibSteamBridge-206060',
          retryAfterFailure: false
        },
        flightId: FLIGHT_HANDED_BACK
      }
    }),
    calls: [{ op: 'withoutSteamRoute', once: false }]
  },
  // ---- the settings, the known fixes and the per-game env as they reach the payload ----
  {
    // A per-game key replaces a same-named (case-insensitive) global entry once; every other global entry stays.
    id: ID('per-game-env-replaces-a-global-entry'),
    tag: 'none',
    script: {
      settings: {
        enviromentOptions: [
          { key: 'WINEESYNC', value: '1' },
          { key: 'KEEP_ME', value: 'yes' }
        ]
      }
    },
    gameEnv: [{ key: 'wineesync', value: '0' }]
  },
  {
    id: ID('known-fix-env-and-launch-args'),
    tag: 'none',
    knownFix: {
      envVariables: { CX_GRAPHICS_BACKEND: 'dxvk' },
      launchArgs: ['-skipintro', '-windowed']
    }
  },
  {
    id: ID('known-fix-exe-override-applied'),
    tag: 'none',
    bottle: { files: { 'bin/Alternate.exe': 'MZ alternate exe\n' } },
    knownFix: { exeOverride: 'bin/Alternate.exe', launchArgs: ['-safe'] }
  },
  {
    id: ID('known-fix-exe-override-missing-ignored'),
    tag: 'none',
    knownFix: { exeOverride: 'missing/Nowhere.exe' }
  },
  {
    // The tier-2 profile's `shimFeatures` become the helper's `fixLines`; a key the cfg does not know is dropped.
    id: ID('known-fix-shim-lines-in-helper'),
    tag: 'none',
    knownFixProfile: {
      shimFeatures: {
        'wgl.hideExtensions': ['WGL_ARB_create_context*'],
        'not.a.feature': ['dropped']
      }
    }
  },
  {
    // The verbs install through the Rust winetricks channel, behind a `winetricks` status frame.
    id: ID('known-fix-winetricks-verb'),
    tag: 'none',
    knownFix: { winetricks: ['vcrun2022'] },
    rust: () => ({ wine_winetricks_install: ['installed'] })
  },
  {
    // A `runInPrefix` entry runs in the bottle through the command runner, behind a `redist` status frame.
    id: ID('known-fix-run-in-prefix-runs-a-wine-command'),
    tag: 'none',
    bottle: { files: { 'redist/setup.exe': 'MZ redist setup\n' } },
    knownFix: { runInPrefix: ['redist/setup.exe'] }
  },
  {
    // The measured per-title DLL override (Overlooting's nvapi64): one `reg add` through the command runner.
    id: ID('dll-override-overlooting'),
    tag: 'none',
    script: { appId: '3410180' }
  },
  // ---- the connectivity reading and the stored launch target ----
  {
    // Offline reaches the exe resolve (which reads the stored target in Rust) and the payload.
    id: ID('offline-uses-stored-target'),
    tag: 'none',
    script: { offline: true }
  },
  {
    // The title's stored working directory, contained in its install root, is the start folder of the payload.
    id: ID('launch-target-working-dir-is-the-start-folder'),
    tag: 'none',
    bottle: { files: { 'bin/readme.txt': 'bin\n' } },
    bridgeVerdict: () => ({
      launchTarget: {
        executable: 'LaunchFixture.exe',
        installdir: 'Launch Fixture Game',
        workingdir: 'bin'
      }
    })
  },
  {
    // A working directory that escapes the install root is ignored: the start folder is the install root.
    id: ID('launch-target-unsafe-working-dir-uses-the-install-root'),
    tag: 'none',
    bridgeVerdict: () => ({
      launchTarget: {
        executable: 'LaunchFixture.exe',
        installdir: 'Launch Fixture Game',
        workingdir: '../../..'
      }
    })
  },
  // ---- the engine selection ----
  {
    // CrossOver is missing and the built-in engine is installed: it is selected, the bottle is prepared for it and
    // the player is told once with a toast.
    id: ID('engine-builtin-when-crossover-missing'),
    tag: 'builtin-engine-selection',
    extraFiles: BUILTIN_ENGINE_FILES,
    rust: (ctx) => ({
      engine_decide_launch: builtinDecision(ctx.home),
      engine_preflight_crossover: { kind: 'missing' },
      engine_is_crossover_missing: true
    })
  },
  {
    // Offline with CrossOver missing and the pinned engine not on disk: nothing can start, so the head refuses
    // before the engine decision is asked for.
    id: ID('engine-offline-crossover-missing-refused'),
    tag: 'builtin-engine-selection',
    script: { offline: true },
    rust: () => ({ engine_is_crossover_missing: true })
  },
  {
    id: ID('engine-override-unavailable'),
    tag: 'builtin-engine-selection',
    rust: () => ({
      engine_decide_launch: {
        kind: 'unavailable',
        override: 'pinned',
        detail: 'the pinned engine is not installed'
      }
    })
  },
  {
    // The decision names a built-in engine whose binaries are not on disk: the selection is rejected.
    id: ID('engine-selection-rejected'),
    tag: 'builtin-engine-selection',
    rust: (ctx) => ({
      engine_decide_launch: builtinDecision(ctx.home),
      engine_preflight_crossover: { kind: 'missing' },
      engine_is_crossover_missing: true
    })
  },
  {
    id: ID('engine-prepare-shared-bottle'),
    tag: 'builtin-engine-selection',
    rust: () => ({
      engine_bottle_prepare: {
        ok: false,
        reason: 'shared-bottle',
        detail: 'the bottle is the shared bridge bottle'
      }
    })
  },
  {
    id: ID('engine-prepare-bottle-busy'),
    tag: 'builtin-engine-selection',
    rust: () => ({
      engine_bottle_prepare: {
        ok: false,
        reason: 'bottle-busy',
        detail: 'another game is running in this bottle'
      }
    })
  },
  {
    id: ID('engine-prepare-marker-newer'),
    tag: 'builtin-engine-selection',
    rust: () => ({
      engine_bottle_prepare: {
        ok: false,
        reason: 'marker-newer',
        detail: 'the bottle marker is from a newer GameLib'
      }
    })
  },
  {
    // Any other reason refuses with no dialog: the selection is dropped and the Play ends.
    id: ID('engine-prepare-other-reason-refuses-silently'),
    tag: 'builtin-engine-selection',
    rust: () => ({
      engine_bottle_prepare: {
        ok: false,
        reason: 'switch-failed',
        detail: 'the engine switch failed'
      }
    })
  },
  {
    // Never start on CrossOver over DXVK-macOS DLLs: a restore that failed refuses the launch.
    id: ID('engine-crossover-restore-dxvk-failed'),
    tag: 'builtin-engine-selection',
    rust: () => ({
      engine_bottle_prepare: {
        ok: false,
        reason: 'dxvk-failed',
        detail: 'the DXVK restore failed'
      }
    })
  },
  {
    // The built-in engine is best-effort: missing DXVK degrades Direct3D but is not a launch blocker.
    id: ID('engine-builtin-dxvk-failed-continues'),
    tag: 'builtin-engine-selection',
    extraFiles: BUILTIN_ENGINE_FILES,
    rust: (ctx) => ({
      engine_decide_launch: builtinDecision(ctx.home),
      engine_preflight_crossover: { kind: 'missing' },
      engine_is_crossover_missing: true,
      engine_bottle_prepare: {
        ok: false,
        reason: 'dxvk-failed',
        detail: 'the DXVK setup failed'
      }
    })
  },
  {
    // A refused record must not stop a launch that is otherwise ready.
    id: ID('engine-record-decision-rejects-still-launches'),
    tag: 'builtin-engine-selection',
    rust: () => ({
      engine_state_record_decision: rejects('engine:record-refused scripted')
    })
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The replies every case starts from: a healthy CrossOver title whose shim was just placed, online, no engine override. */
function scriptDefaults(p: SteamBridgeOracleProfile, ctx: CaseContext): void {
  scriptHeadScans(p)
  p.scriptRust('steambridge_bottle_settle', { cancelled: true })
  p.scriptRust('steamlib_bridge_running', null)
  p.scriptRust('steambridge_session_phase', { phase: null })
  p.scriptRust('steambridge_resolve_launch_exe', { exe: ctx.exePath })
  p.scriptRust('steambridge_place_shim', PLACED_WITH_VERDICT(ctx.shimPath))
  // The owner's session answer carries the app's flag at a rising `rev`, as the mirror applies it.
  let rev = 0
  p.scriptRust('steamlib_bridge_failed', (args: unknown) => {
    rev += 1
    return {
      rev,
      inFlight: false,
      aborted: false,
      bridgeFailed: (args as [{ op: string }])[0].op === 'mark'
    }
  })
  p.scriptRust('knownfix_report_detected', 'disabled')
  // The engine: CrossOver is healthy, the bottle is already on it.
  p.scriptRust('engine_decide_launch', CROSSOVER_DECISION)
  p.scriptRust('engine_bottle_prepare', { ok: true, changed: false })
  p.scriptRust('engine_state_record_decision', true)
  p.scriptRust('engine_is_crossover_missing', false)
  p.scriptRust('engine_preflight_crossover', CROSSOVER_DECISION.preflight)
  p.scriptRust('engine_selection_clear', null)
  p.scriptRust('engine_bottle_reconcile_marker', 'crossover')
  // The runner check a TCP launch makes ends the bottle's old wineserver session first: nothing was running.
  p.scriptRust('steambridge_bottle_stop', { killed: true })
  // The launch op: started, generation 1, the helper ready.
  p.scriptRust('steambridge_launch', LAUNCH_STARTED)
}

/** The `{ level, message }` list of the logger mock's calls since the last take, in call order across the three levels. */
function captureLogs(): { take(): Array<{ level: string; message: string }> } {
  const levels = [
    ['info', logInfo as unknown as jest.Mock],
    ['warn', logWarning as unknown as jest.Mock],
    ['error', logError as unknown as jest.Mock]
  ] as const
  const seen = new Map<string, number>(
    levels.map(([level, mock]) => [level, mock.mock.calls.length])
  )
  return {
    take() {
      const entries: Array<{ level: string; message: string; order: number }> =
        []
      for (const [level, mock] of levels) {
        const from = seen.get(level) ?? 0
        mock.mock.calls.slice(from).forEach((call, i) => {
          entries.push({
            level,
            message: String(call[0]),
            order: mock.mock.invocationCallOrder[from + i] ?? 0
          })
        })
        seen.set(level, mock.mock.calls.length)
      }
      return entries
        .sort((a, b) => a.order - b.order)
        .map(({ level, message }) => ({ level, message }))
    }
  }
}

/** Lets the head's fire-and-forget tails (the running-set sync, a dialog's dynamic import) settle. */
async function settleTails(): Promise<void> {
  for (let round = 0; round < 8; round += 1) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: HeadCase
): Promise<{
  seed: Record<string, string>
  config?: Record<string, unknown>
  stores: Record<string, unknown>
  steps: GoldenStep[]
}> {
  // The recording is platform-stable: pin the host platform and clear the shell overrides a developer may carry.
  const platformDescriptor = Object.getOwnPropertyDescriptor(
    process,
    'platform'
  ) as PropertyDescriptor
  Object.defineProperty(process, 'platform', {
    ...platformDescriptor,
    value: 'darwin'
  })
  const savedSwitch = process.env[OTHER_SESSION_SWITCH]
  delete process.env[OTHER_SESSION_SWITCH]
  const savedRoot = process.env.GAMELIB_STEAM_ROOT_DEFAULT
  delete process.env.GAMELIB_STEAM_ROOT_DEFAULT

  try {
    const appId = def.script?.appId ?? HEAD_APP
    const seeded = def.noBottle
      ? { seed: {} as Record<string, string> }
      : seedHeadBottle(p, appId, def.bottle)
    const extraSeed = seedProfileFiles(p, def.extraFiles ?? {})
    const fixSeed = def.knownFixProfile
      ? seedKnownFixProfile(p, appId, def.knownFixProfile)
      : {}
    const tierOneSeed = def.knownFix ? seedKnownFix(p, appId, def.knownFix) : {}
    // The user's own `off` keeps the overlay (97.2's) out of every case but the `overlay-on-*` ones.
    const overlayChoice = def.overlay ? (def.overlay.override ?? 'on') : 'off'
    const overlaySeed =
      overlayChoice === 'none'
        ? {}
        : seedOverlayOverride(p, appId, overlayChoice)
    const overlayWorld = def.overlay
      ? seedOverlayWorld(p, { clone: 'cached', ...(def.overlay.world ?? {}) })
      : undefined
    const toolScript = def.overlay
      ? createToolScript(def.overlay.tools ?? CACHED_CLONE_TOOLS)
      : undefined
    toolScript?.install()
    const envSeed = def.gameEnv ? seedGameEnv(p, appId, def.gameEnv) : {}
    const exePath = headExePath(p, appId)
    const ctx: CaseContext = {
      exePath,
      shimPath: exePath.replace(/[^/]+$/, 'steam_api.dll'),
      appId,
      home: p.home
    }
    const storeSeed: Record<string, unknown> = {
      // An overlay-on case holds the app's stored metadata entry (an empty bridge record) from the start, as the library owner
      // would: the Rust never creates one, so a case without it would be a delta of its own (97-10).
      ...(def.bridgeVerdict || def.overlay
        ? seedBridgeVerdictStore(
            p,
            appId,
            def.bridgeVerdict ? def.bridgeVerdict(ctx) : {}
          )
        : {}),
      ...(def.directVerdict
        ? seedDirectLaunchVerdict(p, appId, {
            installPath: dirname(exePath),
            buildid: '1234567',
            verdict: def.directVerdict
          })
        : {})
    }
    // The stores' own files are part of the seeded tree, not of the first step.
    seedProfileFiles(p, {})
    scriptDefaults(p, ctx)
    if (overlayWorld) {
      p.scriptRust(
        RUST_ENGINE_CX_RESOLVE_BIN_DIR,
        overlayCrossoverBinDir(p.home)
      )
      p.scriptRust(RUST_ENGINE_STATE_PUBLISH_OVERLAY_NOTICE, true)
    }
    for (const [channel, reply] of Object.entries(def.rust?.(ctx) ?? {})) {
      p.scriptRust(channel, reply)
    }
    const logs = captureLogs()
    const headRig = createHeadRig(
      p,
      def.script ?? {},
      checkConnectivityNow as unknown as jest.Mock
    )
    // The head rig's paths hold no built overlay dylib and its CrossOver lookup reads the machine's `/Applications`: an
    // overlay case runs the same head over the world's (`headRig.ts` is not edited, so its deps are copied).
    const rig = overlayWorld
      ? {
          ...headRig,
          handle: {
            ...headRig.handle,
            deps: {
              ...headRig.deps,
              paths: overlayWorldPaths(p, overlayWorld),
              steamBottle: {
                ...headRig.deps.steamBottle,
                resolveCrossoverWine: (label: string) =>
                  overlayCrossoverWine(p.home, label)
              }
            }
          }
        }
      : headRig

    const steps: GoldenStep[] = []
    /** What a step recorded of the head's own books: the app's stored bridge record after the call. */
    const bridgeRecord = (): unknown =>
      JSON.parse(
        JSON.stringify(
          p.stores.steam.steamMetadataStore.get(appId)?.bridge ?? null
        )
      )
    /** Closes one step: what the profile recorded, the op's payload lifted out, and the head's own bookkeeping. */
    const closeStep = (
      op: string,
      input: Record<string, unknown>,
      result: Record<string, unknown>
    ): void => {
      const step = recordStep(p, op, input, {})
      const launched = step.rust.find(
        (entry) => entry.channel === 'steambridge_launch'
      )
      step.result = {
        ...result,
        launchInput: launched ? (launched.args[0] ?? null) : null,
        wineCommands: rig.takeWineCommands(),
        drmSetups: rig.takeDrmSetups(),
        windowRaises: rig.takeWindowRaises(),
        bridgeRecord: bridgeRecord(),
        ...(toolScript ? { overlayTools: toolScript.calls.splice(0) } : {}),
        logs: logs.take()
      }
      steps.push(step)
    }

    for (const call of def.calls ?? [{ op: 'play' as const }]) {
      if (call.op === 'play') {
        const answer = await launchBridgeGame(rig.handle, call.opts)
        await settleTails()
        closeStep(
          'play',
          {
            appId,
            offline: def.script?.offline === true,
            opts: call.opts ?? null
          },
          { answer }
        )
      } else if (call.op === 'playTwice') {
        // The first Play is held in the launch op; the second, for the same app, arrives while it is pending.
        let release: () => void = () => undefined
        const gate = new Promise<void>((resolve) => {
          release = resolve
        })
        p.scriptRust('steambridge_launch', async () => {
          await gate
          return LAUNCH_STARTED
        })
        const first = launchBridgeGame(rig.handle)
        await settleTails()
        const second = launchBridgeGame(rig.handle)
        await settleTails()
        release()
        const answers = await Promise.all([first, second])
        await settleTails()
        closeStep(
          'playTwice',
          { appId, offline: false, plays: 2 },
          { answers, sameRun: first === second }
        )
      } else {
        const gameDir = dirname(exePath)
        const route = {
          kind: 'bridge-without-steam' as const,
          input: {
            appId,
            host: 'darwin' as const,
            kind: 'bridge' as const,
            installPath: gameDir,
            buildid: '1234567'
          },
          once: call.once
        }
        const handedBack: unknown[] = []
        const answer = await launchBridgeWithoutSteam(
          rig.handle,
          route,
          FLIGHT_ADOPTED,
          (next) => {
            handedBack.push(next)
            return Promise.resolve(true)
          }
        )
        await settleTails()
        closeStep(
          'withoutSteamRoute',
          { appId, route, flightId: FLIGHT_ADOPTED },
          { answer, runRouteCalls: handedBack }
        )
      }
    }
    if (toolScript && toolScript.remaining() > 0) {
      throw new Error(
        `${toolScript.remaining()} scripted tool repl(ies) never taken`
      )
    }
    return {
      seed: {
        ...seeded.seed,
        ...extraSeed,
        ...fixSeed,
        ...tierOneSeed,
        ...overlaySeed,
        ...(overlayWorld?.record.files ?? {}),
        ...envSeed
      },
      config: overlayWorld?.record.config,
      stores: storeSeed,
      steps
    }
  } finally {
    engineSelectionView.reset()
    Object.defineProperty(process, 'platform', platformDescriptor)
    if (savedSwitch === undefined) delete process.env[OTHER_SESSION_SWITCH]
    else process.env[OTHER_SESSION_SWITCH] = savedSwitch
    if (savedRoot === undefined) delete process.env.GAMELIB_STEAM_ROOT_DEFAULT
    else process.env.GAMELIB_STEAM_ROOT_DEFAULT = savedRoot
  }
}

describe('steam bridge oracle: launch_head', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, config, stores, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      // A head that reaches a channel the case did not script would be swallowed by a caller that logs and goes on.
      expect(recorded).not.toContain('unscripted')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          seed: { files: seed, stores, ...(config ? { config } : {}) },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, LAUNCH_HEAD_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, LAUNCH_HEAD_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_HEAD_FLOOR)
  })
})
