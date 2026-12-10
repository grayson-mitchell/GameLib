/**
 * The bridged Play's launch body oracle (Phase 96-20, 96-22): the `launch_flow` golden family the 96.2 Rust launch op is held
 * to (record before port, 95.3 Pitfall 1). It drives the real `launchBridgeGameBody` over a fake HOME that holds the
 * app's per-game bridge bottle, after the helper cutover (96-17): `ensureLaunchHelperReady` is one
 * `steambridge_helper_ensure` call, so every helper call the launch makes is the recorded rustInvoke the 96.2 launch op
 * replaces with an in-process call.
 *
 * Nothing real runs (T-96-48): the command runner, the process monitors and every rustInvoke are scripted (`launchRig.ts`),
 * the harness rejects an unscripted channel by name, and the bottle is a directory tree inside the profile's fake HOME.
 * Each step records its input, the answer, the rustInvoke calls in order, the frames and notices the launch sent, the
 * `gamelib_bridge.cfg` it wrote (the secret as `<secret>`), the wine launches it asked for (the final settings, the
 * command parts, the start folder, `wait`), the monitor starts and every `backend/logger` line. D-06: the data the Rust
 * launch op takes as input is recorded as data; the DRM-mode and overlay preparation are 97's and appear only as what
 * they hand over. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from
 * Rust); the default run recomputes and compares byte for byte.
 *
 * The setup frame a Steam-state cause already got from Rust's helper ensure is Rust's own and is not part of what is
 * recorded here (the ensure is scripted): the launch's own `steamBridgeSetupRequired` frame is. 96.2 owns how the two
 * compose when the launch op calls the ensure in process.
 *
 * 96-22 records the rest of the family: the wine-launch half (`fireBridgeWineLaunch`) with the monitor's callbacks and the
 * wine child's exit played by the case (`then` steps, each its own recorded step with its own `atMs`), the launch
 * deadline's arm, cancel and where a fired one lands, the shared-redist step, the known fixes that reach the wine command,
 * the without-Steam direct launch and the dead-wineserver watch. The monitor is scripted, so what the monitor itself
 * sends (`launching`, `playing`, `done`) is not part of this family; the launch's own reactions to the monitor's
 * callbacks are.
 */
import { join } from 'path'
import { launchBridgeGameBody } from 'backend/storeManagers/steam/gameBridgeLaunch'
import type { BridgeLaunchOptions } from 'backend/storeManagers/steam/gameBridgeLaunch'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { bridgeDeadlines } from 'backend/enginewine/deadline'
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
import { captureBottleLogs } from 'backend/testUtils/steamBridgeOracle/bottleRig'
import {
  LAUNCH_APP,
  LAUNCH_PORT,
  LAUNCH_SECRET,
  OVERLAY_INPUT_FILES,
  buildLaunchHandle,
  launchExePath,
  readWrittenCfg,
  redactStep,
  scriptLaunchScans,
  seedLaunchBottle,
  seedKnownFix,
  seedKnownFixProfile,
  seedOverlayOverride,
  type LaunchBottleOptions,
  type LaunchScript
} from 'backend/testUtils/steamBridgeOracle/launchRig'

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

const FAMILY = 'launch_flow'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
const LAUNCH_FLOW_FLOOR = 56

const SWITCH = 'GAMELIB_STEAM_OTHER_SESSION_CHECK'

/** What the scripted `steambridge_helper_ensure` answers when a case does not say otherwise. */
const ENSURE_READY = {
  status: 'ready',
  ready: true,
  port: LAUNCH_PORT,
  secret: LAUNCH_SECRET
}

/** The placement of a shim that was already in place (no verdict, nothing to persist). */
const PLACED_ALREADY = (shimPath: string) => ({
  status: 'already-placed',
  shimPath,
  drmWrapper: 'none',
  drm: null,
  exeArch: 'x86'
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

/** What a case's scripted replies are built from: the app's exe, the shim beside it and the profile root. */
interface CaseContext {
  exePath: string
  shimPath: string
  appId: string
  home: string
}

/**
 * One thing the monitor, the wine child or the clock does after the launch returned. Each is its own recorded step with
 * its own `atMs`, so the golden shows what the launch did in answer, in order (the callbacks the rig captured from
 * `startBottleProcessMonitor` are the real ones; what the monitor itself sends, `launching` / `playing` / `done`, is the
 * monitor's own family and is not part of this one).
 */
interface DriveStep {
  op:
    | 'monitorFirstMatch'
    | 'monitorGameGone'
    | 'monitorLauncherExitedBeforeMatch'
    | 'monitorServerGone'
    | 'wineSettles'
    | 'wineRejects'
    | 'deadlineFires'
    | 'playAgain'
  /** Virtual time that passes before the step. */
  afterMs?: number
  /** Which monitor start (or wine launch) the step plays, by order. Default the last. */
  session?: number
  /** `wineSettles`: the wrapper's exit code. Omitted, the process ended by a signal. */
  code?: number
  /** `wineRejects`: the error's message. */
  message?: string
  /** Re-scripts Rust channels from here on (a later reply for a channel the launch already used). */
  rust?: (ctx: CaseContext) => Record<string, unknown>
}

interface LaunchCase {
  id: string
  tag: GateTag
  script?: LaunchScript
  bottle?: LaunchBottleOptions
  /** Leave the Steam overlay on its default (on). Otherwise the user's own `off` keeps overlay data out of the case. */
  overlayDefault?: boolean
  /** Leave the bottle tree out: the launch finds no bridge bottle on disk. */
  noBottle?: boolean
  /** The title's local tier-2 known-fix profile: its `shimFeatures` become `fix.` lines in the cfg. */
  knownFixProfile?: Record<string, unknown>
  /** The title's local tier-1 known fix: its env, launch arguments and exe override reach the wine command. */
  knownFix?: Record<string, unknown>
  /** What happens after the launch returned, in order. */
  then?: DriveStep[]
  /** Files under the fake HOME outside the bottle (path relative to `<HOME>`, content). */
  extraFiles?: Record<string, string>
  opts?: BridgeLaunchOptions
  /** Rust channel replies, by name: a value, or a function of the request args (it may throw). Win over the defaults. */
  rust?: (ctx: CaseContext) => Record<string, unknown>
}

const ID = (name: string): string => `launch_flow--${name}`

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

/** A fresh placement that carries a verdict with an interface-version pool the cfg must hand to the shim. */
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

/** A Steam CEG title: the placement carries the markers, the launch refuses it. */
const CEG_PLACEMENT = (shimPath: string) => ({
  ...PLACED_ALREADY(shimPath),
  drm: { kind: 'ceg', markers: ['STEAM_SPLIT_GUID'] }
})

/** A helper that is not ready: no port, no secret. */
const ENSURE_NOT_READY = (status: string) => ({ status, ready: false })

/** Throws, so a scripted channel rejects. */
const rejects = (message: string) => (): never => {
  throw new Error(message)
}

/** An exe that exists under the fake HOME but outside the bottle, for the cfg write's containment refusals. */
const OUTSIDE_REL = 'Library/Application Support/Outside/Elsewhere.exe'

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
 * The engine decision when CrossOver is missing and the pinned built-in engine (Wine-Staging) is installed under
 * `home`: the fallback engine the 87 owed check 56b-1 launches on.
 */
const builtinDecision = (home: string) => ({
  kind: 'use',
  selection: {
    kind: 'pinned',
    pinId: 'wine-staging-fixture',
    reason: 'cx-missing',
    wineBin: join(home, BUILTIN_ENGINE_REL, 'bin', 'wine'),
    wineserverBin: join(home, BUILTIN_ENGINE_REL, 'bin', 'wineserver'),
    label: 'Wine-Staging (fixture)',
    version: '11.0',
    dxvk: { dir: join(home, BUILTIN_ENGINE_REL, 'dxvk'), version: '2.5.3' }
  },
  preflight: { kind: 'missing' },
  pin: null,
  needsDownload: false,
  override: 'automatic',
  logLines: ['engine=wine-staging 11.0 (CrossOver missing)']
})

/** What the redist step answers for a pass that installed a component. */
const REDIST_INSTALLED = {
  status: 'settled',
  installed: ['vcredist2022'],
  failed: []
}

/** The reap answer of a bottle whose wineserver and game are both running (the server watch's `observe` read). */
const BOTTLE_WITH_SERVER = (args: unknown) => {
  const scope = (args as [{ scope?: string }])[0]?.scope
  return {
    found: [
      { pid: 4242, name: 'wineserver' },
      { pid: 4300, name: 'LaunchFixture.exe' }
    ],
    terminated: scope === 'all' ? 2 : 0,
    killed: 0,
    kept: []
  }
}

const CASES: LaunchCase[] = [
  // ---- the tracer: one whole bridged Play ----
  {
    id: ID('tcp-bridge-launch-succeeds'),
    tag: 'launch-verified-relaunch'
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
  // ---- the engine cannot be chosen or the bottle cannot be switched ----
  {
    id: ID('engine-selection-fails-override-unavailable'),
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
    id: ID('engine-selection-fails-bottle-busy'),
    tag: 'builtin-engine-selection',
    rust: () => ({
      engine_bottle_prepare: {
        ok: false,
        reason: 'bottle-busy',
        detail: 'another game is running in this bottle'
      }
    })
  },
  // ---- the shim ----
  {
    id: ID('shim-not-built'),
    tag: 'none',
    rust: () => ({
      steambridge_place_shim: { status: 'shim-not-built', arch: 'x86' }
    })
  },
  {
    id: ID('shim-not-built-win64-has-its-own-reason'),
    tag: 'none',
    rust: () => ({
      steambridge_place_shim: { status: 'shim-not-built', arch: 'x64' }
    })
  },
  {
    id: ID('shim-error'),
    tag: 'none',
    rust: () => ({
      steambridge_place_shim: {
        status: 'error',
        error: 'could not write the shim'
      }
    })
  },
  {
    id: ID('shim-reply-malformed-reads-as-error'),
    tag: 'none',
    rust: () => ({ steambridge_place_shim: { status: 'whatever' } })
  },
  {
    id: ID('ceg-refused'),
    tag: 'ceg-dead-end',
    rust: (ctx) => ({ steambridge_place_shim: CEG_PLACEMENT(ctx.shimPath) })
  },
  // ---- direct launches: no helper, no cfg ----
  {
    id: ID('no-steam-api-direct-launch'),
    tag: 'none',
    rust: () => ({ steambridge_place_shim: NO_STEAM_API })
  },
  {
    id: ID('withheld-direct-launch'),
    tag: 'none',
    rust: () => ({ steambridge_place_shim: WITHHELD })
  },
  // ---- the helper is not ready ----
  {
    id: ID('helper-not-ready-bridge-cause-marks-failed'),
    tag: 'none',
    rust: () => ({
      steambridge_helper_ensure: ENSURE_NOT_READY('unreachable')
    })
  },
  {
    id: ID('helper-not-ready-not-inited-marks-failed'),
    tag: 'none',
    rust: () => ({
      steambridge_helper_ensure: ENSURE_NOT_READY('not-inited')
    })
  },
  {
    // WR-01: a REJECTED ensure is not a verdict on the game's bridge: the Play ends with no launch, no mark and no
    // setup message (so no bottled-Steam fallback). The cases above are resolved answers and keep their arm.
    id: ID('helper-ensure-rejects-ends-the-play-cleanly'),
    tag: 'none',
    rust: () => ({
      steambridge_helper_ensure: rejects('steambridge:not-ready')
    })
  },
  {
    id: ID('helper-not-ready-steam-cause-no-mark'),
    tag: 'helper-steam-wait',
    rust: () => ({
      steambridge_helper_ensure: ENSURE_NOT_READY('steam-not-running')
    })
  },
  {
    id: ID('helper-not-ready-steam-not-signed-in-no-mark'),
    tag: 'helper-steam-wait',
    rust: () => ({
      steambridge_helper_ensure: ENSURE_NOT_READY('steam-not-signed-in')
    })
  },
  {
    id: ID('helper-other-session-playing-no-mark'),
    tag: 'none',
    rust: () => ({
      steambridge_helper_ensure: ENSURE_NOT_READY('other-session-playing')
    })
  },
  // ---- the cfg cannot be written ----
  {
    id: ID('cfg-write-error-exe-outside-the-bottle'),
    tag: 'none',
    extraFiles: { [OUTSIDE_REL]: 'MZ outside exe\n' },
    rust: (ctx) => ({
      steambridge_resolve_launch_exe: { exe: join(ctx.home, OUTSIDE_REL) }
    })
  },
  {
    id: ID('cfg-write-error-shim-path-outside-the-bottle'),
    tag: 'none',
    rust: (ctx) => ({
      steambridge_place_shim: PLACED_ALREADY(join(ctx.home, OUTSIDE_REL))
    })
  },
  // ---- the helper answers, the launch goes ahead ----
  {
    id: ID('fallback-identity-launches-with-limited-notice'),
    tag: 'none',
    rust: () => ({
      steambridge_helper_ensure: {
        status: 'fallback-identity',
        ready: true,
        port: LAUNCH_PORT,
        secret: LAUNCH_SECRET
      }
    })
  },
  {
    id: ID('placed-with-verdict-persists-it-and-writes-its-interface-versions'),
    tag: 'none',
    rust: (ctx) => ({
      steambridge_place_shim: PLACED_WITH_VERDICT(ctx.shimPath)
    })
  },
  {
    id: ID('known-fix-shim-feature-lines-ride-in-the-cfg'),
    tag: 'none',
    knownFixProfile: {
      shimFeatures: {
        'wgl.hideExtensions': ['WGL_ARB_create_context*'],
        'not.a.feature': ['dropped']
      }
    }
  },
  {
    id: ID('offline-launch-uses-the-stored-target'),
    tag: 'none',
    script: { offline: true }
  },
  // ---- the overlay setup fails: the launch goes ahead without it ----
  {
    id: ID('overlay-unavailable-launches-without-it'),
    tag: 'none',
    overlayDefault: true
  },
  // ---- DRM mode (97's): only that the arm was taken and what it was handed ----
  {
    id: ID('drm-arm-taken'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    script: {
      drmSetup: {
        status: 'error',
        step: 'bottle-stage',
        cause: 'scripted: the DRM-mode setup is 97'
      }
    }
  },
  // ---- a whole session: the monitor's callbacks and the wine child's exit, played by the case ----
  {
    id: ID('game-starts-then-exits-on-its-own'),
    tag: 'launch-verified-relaunch',
    then: [
      { op: 'monitorFirstMatch', afterMs: 9000 },
      { op: 'monitorGameGone', afterMs: 600000 }
    ]
  },
  {
    id: ID('builtin-engine-launch-registers-then-clears-the-selection'),
    tag: 'builtin-engine-selection',
    extraFiles: BUILTIN_ENGINE_FILES,
    rust: (ctx) => ({
      engine_decide_launch: builtinDecision(ctx.home),
      engine_preflight_crossover: { kind: 'missing' },
      engine_is_crossover_missing: true
    }),
    then: [
      { op: 'monitorFirstMatch', afterMs: 12000 },
      { op: 'monitorGameGone', afterMs: 900000 }
    ]
  },
  // ---- the launcher exits, or the wine launch fails, before any game process matched ----
  {
    id: ID('launcher-exits-before-any-match'),
    tag: 'none',
    then: [
      { op: 'wineSettles', afterMs: 4000, code: 1 },
      { op: 'monitorLauncherExitedBeforeMatch' }
    ]
  },
  {
    id: ID('launcher-exits-cleanly-before-any-match-says-nothing'),
    tag: 'none',
    then: [
      { op: 'wineSettles', afterMs: 4000, code: 0 },
      { op: 'monitorLauncherExitedBeforeMatch' }
    ]
  },
  {
    id: ID('launcher-killed-by-a-signal-before-any-match-counts-as-abnormal'),
    tag: 'none',
    then: [
      { op: 'wineSettles', afterMs: 4000 },
      { op: 'monitorLauncherExitedBeforeMatch' }
    ]
  },
  {
    id: ID('launcher-exit-after-the-game-matched-leaves-the-deadline-alone'),
    tag: 'none',
    then: [
      { op: 'monitorFirstMatch', afterMs: 9000 },
      { op: 'wineSettles', afterMs: 1000, code: 0 }
    ]
  },
  {
    id: ID('wine-launch-rejects'),
    tag: 'none',
    then: [
      {
        op: 'wineRejects',
        afterMs: 500,
        message: 'wine: could not start the wrapper (scripted)'
      }
    ]
  },
  // ---- the deadline ----
  {
    id: ID('deadline-fires-before-first-match'),
    tag: 'deadline-fired',
    // The deadline fires while the redist step runs: the launch finds it fired after the step and goes no further. What a
    // fired deadline does (the stop, the dialog) is the session family's (96-23).
    rust: () => ({
      steambridge_redist_install: () => {
        bridgeDeadlines.fire(LAUNCH_APP)
        return REDIST_INSTALLED
      }
    })
  },
  {
    id: ID('deadline-fires-after-the-wine-launch-before-first-match'),
    tag: 'deadline-fired',
    then: [
      { op: 'deadlineFires', afterMs: 180000 },
      { op: 'monitorFirstMatch', afterMs: 1000 }
    ]
  },
  {
    id: ID('superseded-by-a-second-play'),
    tag: 'none',
    // The second arm replaces the first deadline in Rust; the first handle is stood down here with no cancel sent.
    then: [{ op: 'playAgain', afterMs: 20000 }, { op: 'monitorFirstMatch' }]
  },
  // ---- the shared-redist step ----
  {
    id: ID('redist-step-settled'),
    tag: 'none',
    rust: () => ({ steambridge_redist_install: REDIST_INSTALLED })
  },
  {
    id: ID('redist-step-unsettled-launches-anyway'),
    tag: 'none',
    rust: () => ({
      steambridge_redist_install: {
        status: 'unsettled',
        installed: [],
        failed: ['229']
      }
    })
  },
  {
    id: ID('redist-step-rejects-launches-anyway'),
    tag: 'none',
    rust: () => ({
      steambridge_redist_install: rejects('steambridge:not-ready scripted')
    })
  },
  {
    id: ID('redist-step-skipped-offline'),
    tag: 'none',
    script: { offline: true },
    rust: () => ({
      steambridge_redist_install: {
        status: 'skipped',
        installed: [],
        failed: []
      }
    })
  },
  {
    id: ID('redist-step-offline-status-warns-and-launches'),
    tag: 'none',
    script: { offline: true },
    rust: () => ({
      steambridge_redist_install: {
        status: 'offline',
        installed: [],
        failed: ['229']
      }
    })
  },
  // ---- the known fixes reach the wine command ----
  {
    id: ID('known-fix-env-and-launch-args-ride-the-wine-command'),
    tag: 'none',
    knownFix: {
      envVariables: { CX_GRAPHICS_BACKEND: 'dxvk' },
      launchArgs: ['-skipintro', '-windowed']
    }
  },
  {
    id: ID('known-fix-exe-override-replaces-the-exe'),
    tag: 'none',
    bottle: { files: { 'bin/Alternate.exe': 'MZ alternate exe\n' } },
    knownFix: { exeOverride: 'bin/Alternate.exe', launchArgs: ['-safe'] }
  },
  {
    id: ID('known-fix-exe-override-that-is-missing-is-ignored'),
    tag: 'none',
    knownFix: { exeOverride: 'missing/Nowhere.exe' }
  },
  {
    id: ID('per-game-env-replaces-a-same-named-global-entry'),
    tag: 'none',
    script: {
      settings: {
        enviromentOptions: [
          { key: 'WINEESYNC', value: '1' },
          { key: 'KEEP_ME', value: 'yes' }
        ]
      },
      gameEnv: [{ key: 'wineesync', value: '0' }]
    }
  },
  // ---- without Steam: the exe's own exit tells whether it needed the client ----
  {
    id: ID('without-steam-early-exit-reported'),
    tag: 'none',
    opts: { withoutSteam: { args: ['-windowed'] } },
    then: [
      { op: 'monitorFirstMatch', afterMs: 2000 },
      { op: 'monitorGameGone', afterMs: 3000 }
    ]
  },
  {
    id: ID('without-steam-long-session-reports-nothing'),
    tag: 'none',
    opts: { withoutSteam: { args: [] } },
    then: [
      { op: 'monitorFirstMatch', afterMs: 2000 },
      { op: 'monitorGameGone', afterMs: 600000 }
    ]
  },
  {
    id: ID(
      'without-steam-exits-before-any-match-reports-the-direct-notice-only'
    ),
    tag: 'none',
    opts: { withoutSteam: { args: [] } },
    then: [
      { op: 'wineSettles', afterMs: 3000, code: 1 },
      { op: 'monitorLauncherExitedBeforeMatch' }
    ]
  },
  {
    id: ID('without-steam-wine-launch-rejects-does-not-poison-the-bridge'),
    tag: 'none',
    opts: { withoutSteam: { args: [] } },
    then: [
      {
        op: 'wineRejects',
        afterMs: 500,
        message: 'wine: could not start the wrapper (scripted)'
      }
    ]
  },
  // ---- the headless session: the bottle's wineserver is gone while the game's processes still run ----
  {
    id: ID('headless-wineserver-gone-ends-the-session'),
    tag: 'none',
    then: [
      { op: 'monitorFirstMatch', afterMs: 9000 },
      {
        op: 'monitorServerGone',
        afterMs: 30000,
        rust: () => ({ engine_bottle_reap_survivors: BOTTLE_WITH_SERVER })
      },
      { op: 'monitorGameGone', afterMs: 2000 }
    ]
  },
  {
    id: ID('headless-server-gone-after-the-record-is-replaced-is-ignored'),
    tag: 'none',
    then: [
      { op: 'monitorFirstMatch', afterMs: 9000 },
      { op: 'playAgain', afterMs: 1000 },
      {
        op: 'monitorServerGone',
        session: 0,
        afterMs: 30000,
        rust: () => ({ engine_bottle_reap_survivors: BOTTLE_WITH_SERVER })
      }
    ]
  },
  // ---- the overlay arm hands over its data (97 prepares it; here only what reaches the wine command) ----
  {
    id: ID('overlay-arm-hands-over-its-data'),
    tag: 'builtin-engine-selection',
    overlayDefault: true,
    extraFiles: { ...BUILTIN_ENGINE_FILES, ...OVERLAY_INPUT_FILES },
    rust: (ctx) => ({
      engine_decide_launch: builtinDecision(ctx.home),
      engine_preflight_crossover: { kind: 'missing' },
      engine_is_crossover_missing: true
    }),
    then: [
      { op: 'monitorFirstMatch', afterMs: 12000 },
      { op: 'wineSettles', afterMs: 1000, code: 0 }
    ]
  },
  // ---- a launch without Steam: no shim, no helper, no cfg ----
  {
    id: ID('without-steam-direct-launch'),
    tag: 'none',
    opts: { withoutSteam: { args: ['-windowed'] } }
  },
  {
    id: ID('without-steam-needs-steam-falls-back'),
    tag: 'none',
    bottle: { exe: BIND_EXE },
    opts: { withoutSteam: { args: [] } }
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** The replies every case starts from: a title whose shim is in place and whose helper answers ready. */
function scriptDefaults(p: SteamBridgeOracleProfile, ctx: CaseContext): void {
  scriptLaunchScans(p)
  p.scriptRust('steambridge_resolve_launch_exe', { exe: ctx.exePath })
  p.scriptRust('steambridge_place_shim', PLACED_ALREADY(ctx.shimPath))
  p.scriptRust('steambridge_helper_ensure', ENSURE_READY)
  p.scriptRust('steambridge_helper_stop', { stopped: true })
  p.scriptRust('steambridge_redist_install', {
    status: 'settled',
    installed: [],
    failed: []
  })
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
  p.scriptRust('steamlib_bridge_running', null)
  // The engine: CrossOver is healthy, the bottle is already on it, no deadline fires.
  p.scriptRust('engine_decide_launch', CROSSOVER_DECISION)
  p.scriptRust('engine_bottle_prepare', { ok: true, changed: false })
  p.scriptRust('engine_state_record_decision', true)
  p.scriptRust('engine_is_crossover_missing', false)
  p.scriptRust('engine_preflight_crossover', CROSSOVER_DECISION.preflight)
  p.scriptRust('engine_ledger_mark_running', true)
  p.scriptRust('engine_ledger_mark_stopped', null)
  p.scriptRust('engine_selection_clear', null)
  p.scriptRust('engine_deadline_arm', null)
  p.scriptRust('engine_deadline_cancel', true)
  p.scriptRust('engine_state_publish_overlay_notice', false)
  // The notice stack's next sequence number, from Rust's counter.
  let noticeSeq = 0
  p.scriptRust('steampoll_next_notice_seq', () => (noticeSeq += 1))
}

/** Lets the launch's fire-and-forget tails (a deadline arm, a ledger write, a dialog's dynamic import) settle. */
async function settleTails(): Promise<void> {
  for (let round = 0; round < 8; round += 1) {
    await new Promise<void>((resolve) => setImmediate(resolve))
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: LaunchCase
): Promise<{ seed: Record<string, string>; steps: GoldenStep[] }> {
  // The recording is platform-stable: pin the host platform and clear the shell overrides a developer may carry.
  const platformDescriptor = Object.getOwnPropertyDescriptor(
    process,
    'platform'
  ) as PropertyDescriptor
  Object.defineProperty(process, 'platform', {
    ...platformDescriptor,
    value: 'darwin'
  })
  const savedSwitch = process.env[SWITCH]
  delete process.env[SWITCH]
  const savedRoot = process.env.GAMELIB_STEAM_ROOT_DEFAULT
  delete process.env.GAMELIB_STEAM_ROOT_DEFAULT

  try {
    const appId = def.script?.appId ?? LAUNCH_APP
    const seeded = def.noBottle
      ? { seed: {} as Record<string, string> }
      : seedLaunchBottle(p, appId, def.bottle)
    const extraSeed = seedProfileFiles(p, def.extraFiles ?? {})
    const fixSeed = def.knownFixProfile
      ? seedKnownFixProfile(p, appId, def.knownFixProfile)
      : {}
    const tierOneSeed = def.knownFix ? seedKnownFix(p, appId, def.knownFix) : {}
    const overlaySeed = def.overlayDefault
      ? {}
      : seedOverlayOverride(p, appId, 'off')
    const exePath = launchExePath(p, appId)
    const ctx: CaseContext = {
      exePath,
      shimPath: exePath.replace(/[^/]+$/, 'steam_api.dll'),
      appId,
      home: p.home
    }
    scriptDefaults(p, ctx)
    for (const [channel, reply] of Object.entries(def.rust?.(ctx) ?? {})) {
      p.scriptRust(channel, reply)
    }
    const logs = captureBottleLogs({
      info: logInfo,
      warn: logWarning,
      error: logError
    })
    const rig = buildLaunchHandle(
      p,
      def.script ?? {},
      checkConnectivityNow as unknown as jest.Mock
    )
    const driven = def.then !== undefined

    /** The facts a driven case reads off the launch's own books: whether its record and its engine selection stand. */
    const state = () => ({
      launchRecordHeld:
        rig.deps.steamSession.gameSession.bridgeLaunchBottles.has(appId),
      engineSelection: engineSelectionView.get(appId) ?? null
    })
    /** What one launch recorded, the shape of a `launch` step's result. */
    const launchResult = (answer: boolean) => ({
      answer,
      cfg: readWrittenCfg(p, appId),
      wineLaunches: rig.takeWineLaunches(),
      monitorStarts: rig.takeMonitorStarts(),
      drmSetups: rig.takeDrmSetups(),
      logs: logs.take(),
      ...(driven
        ? {
            monitorEvents: rig.takeMonitorEvents(),
            settles: rig.takeSettles(),
            state: state()
          }
        : {})
    })

    const answer = await launchBridgeGameBody(rig.handle, def.opts)
    // Let the fire-and-forget tails (a deadline arm, a ledger write) settle before the step closes.
    await settleTails()

    const launchStep = recordStep(
      p,
      'launch',
      {
        appId,
        offline: def.script?.offline === true,
        opts: def.opts ?? null
      },
      {}
    )
    launchStep.result = launchResult(answer)
    const steps: GoldenStep[] = [redactStep(launchStep)]

    for (const next of def.then ?? []) {
      if (next.afterMs) p.advance(next.afterMs)
      for (const [channel, reply] of Object.entries(next.rust?.(ctx) ?? {})) {
        p.scriptRust(channel, reply)
      }
      const input: Record<string, unknown> = {
        ...(next.afterMs !== undefined ? { afterMs: next.afterMs } : {}),
        ...(next.session !== undefined ? { session: next.session } : {}),
        ...(next.code !== undefined ? { code: next.code } : {}),
        ...(next.message !== undefined ? { message: next.message } : {})
      }
      let result: Record<string, unknown> = {}
      switch (next.op) {
        case 'monitorFirstMatch':
          rig.drive.firstMatch(next.session)
          break
        case 'monitorGameGone':
          rig.drive.stopped('game-gone', next.session)
          break
        case 'monitorLauncherExitedBeforeMatch':
          rig.drive.stopped('launcher-exited-before-match', next.session)
          break
        case 'monitorServerGone':
          result = {
            serverPid: (await rig.drive.serverGone(next.session)) ?? null
          }
          break
        case 'wineSettles':
          rig.drive.wineSettles(next.code, next.session)
          break
        case 'wineRejects':
          rig.drive.wineRejects(next.message ?? 'wine: scripted', next.session)
          break
        case 'deadlineFires':
          result = { fired: bridgeDeadlines.fire(appId) }
          break
        case 'playAgain': {
          const again = await launchBridgeGameBody(rig.handle, def.opts)
          await settleTails()
          const closed = recordStep(p, next.op, input, {})
          closed.result = launchResult(again)
          steps.push(redactStep(closed))
          continue
        }
      }
      await settleTails()
      const closed = recordStep(p, next.op, input, {})
      closed.result = {
        ...result,
        monitorEvents: rig.takeMonitorEvents(),
        settles: rig.takeSettles(),
        state: state(),
        logs: logs.take()
      }
      steps.push(redactStep(closed))
    }
    // The overlay's attach watch (a bounded, unref'd poll the launch never awaits) ends with the case.
    rig.deps.aborts.abortAll()
    return {
      seed: {
        ...seeded.seed,
        ...extraSeed,
        ...fixSeed,
        ...tierOneSeed,
        ...overlaySeed
      },
      steps
    }
  } finally {
    engineSelectionView.reset()
    bridgeDeadlines.reset()
    Object.defineProperty(process, 'platform', platformDescriptor)
    if (savedSwitch === undefined) delete process.env[SWITCH]
    else process.env[SWITCH] = savedSwitch
    if (savedRoot === undefined) delete process.env.GAMELIB_STEAM_ROOT_DEFAULT
    else process.env.GAMELIB_STEAM_ROOT_DEFAULT = savedRoot
  }
}

describe('steam bridge oracle: launch_flow', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      expect(recorded).not.toContain(LAUNCH_SECRET)
      expect(recorded).not.toMatch(/[0-9a-f]{64}/)
      // A launch that reaches a channel the case did not script would be swallowed by a caller that logs and goes on.
      expect(recorded).not.toContain('unscripted')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          seed: { files: seed },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, LAUNCH_FLOW_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, LAUNCH_FLOW_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, LAUNCH_FLOW_FLOOR)
  })
})
