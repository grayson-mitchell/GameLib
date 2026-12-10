/**
 * The per-game bridge bottle lifecycle oracle (Phase 96-11 and 96-14): the `bottle_lifecycle` golden family the 96.1
 * Rust port is held to (record before port, 95.3 Pitfall 1). It drives the real `provisionBridgeBottle`,
 * `stopPerGameBridgeBottle`, `killBridgeBottleWineServer`, `endPerGameBridgeBottleSession`,
 * `endPerGameBridgeBottleSessionWith`, `discardNewBridgeBottle`, `reapBottleSurvivors`, the settle schedule
 * (`createBottleSettles`, under jest modern fake timers) and the shared-redist adapter `installBridgeSharedRedists`
 * over a fake HOME that holds the app's own bottle and at least one sibling `GameLibSteamBridge-<otherId>` bottle.
 *
 * Nothing real is touched (T-96-24): every engine op is a scripted function the harness records (`bottleRig.ts`), the
 * two programs the lifecycle spawns itself (`cxbottle --create`, `wineserver -k`) are scripted replies that at most
 * write or delete a fixture directory, and every bottle is a directory under the fake HOME. The bottled-Steam bottle
 * (`GameLibSteam`) and `provisionBottle` are not recorded here (D-04: 96.3 records them before its port).
 *
 * Each step records its input, its answer, every `backend/logger` line it produced, the bottle each engine call named
 * (`bottlesNamed`, and the `WINEPREFIX` bottle of each spawn), and the digest of every sibling bottle before and after
 * (T-96-25). The test also asserts, per step, that a sibling was never named and never changed, and that no bottle but
 * the step's own was named. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here,
 * never from Rust); the default run recomputes and compares byte for byte.
 */
import { join } from 'path'
import {
  bridgeBottleFacts,
  discardNewBridgeBottle,
  endPerGameBridgeBottleSession,
  endPerGameBridgeBottleSessionWith,
  installBridgeSharedRedists,
  killBridgeBottleWineServer,
  provisionBridgeBottle,
  stopPerGameBridgeBottle
} from 'backend/storeManagers/steam/bridgeBottleLifecycle'
import { reapBottleSurvivors } from 'backend/storeManagers/steam/bridgeBottleReap'
import { createBottleSettles } from 'backend/storeManagers/steam/bridgeBottleSettle'
import {
  RUST_ENGINE_BOTTLE_KILL_WINESERVER,
  RUST_ENGINE_BOTTLE_REAP_SURVIVORS,
  RUST_STEAMBRIDGE_REDIST_INSTALL
} from 'common/types/sidecarTransport'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { logError, logInfo, logWarning } from 'backend/logger'
import type { GameSettings, WineInstallation } from 'common/types'
import type { EngineSelection, NonCrossoverEngine } from 'common/types/engine'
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
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  CROSSOVER_BIN_DIR,
  advanceBottleTime,
  bottleNamesTouched,
  bottlesRootOf,
  bridgeBottleNameOf,
  captureBottleLogs,
  createBottleDeps,
  seedBareBottleDir,
  seedBridgeBottles,
  treeDigest,
  useBottleVirtualTimers,
  type BottleDepsOptions
} from 'backend/testUtils/steamBridgeOracle/bottleRig'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'bottle_lifecycle'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count
 * is the floor.
 */
const BOTTLE_LIFECYCLE_FLOOR = 64

const SWITCH = 'GAMELIB_STEAM_OTHER_SESSION_CHECK'
const OWN = '206060'
const SIBLING = '1284190'

/** A pinned (non-CrossOver) engine, as the engine registry would hold it for the game. */
const BUILTIN_ENGINE: NonCrossoverEngine = {
  wineBin: '/fixed/engines/wine/bin/wine',
  wineserverBin: '/fixed/engines/wine/bin/wineserver',
  label: 'Wine Staging',
  version: 'fixture-1',
  dxvk: null
}
const PINNED_SELECTION: EngineSelection = {
  kind: 'pinned',
  pinId: 'wine-staging-fixture',
  reason: 'override',
  ...BUILTIN_ENGINE
}
const CROSSOVER_SELECTION: EngineSelection = {
  kind: 'crossover',
  reason: 'cx-healthy',
  crossoverBuild: '24.0.2',
  binDir: CROSSOVER_BIN_DIR
}

interface ProvisionArgs {
  bottleName: string
  wineVersion?: WineInstallation
  fallbackEngine?: NonCrossoverEngine
  fallbackPinId?: string
  createTimeoutMs?: number
  /** Hand the call an `AbortSignal` that is already aborted. */
  aborted?: boolean
  /**
   * Hand the call an `AbortSignal` the engine aborts while the creation is in flight: from inside the `cxbottle --create`
   * spawn (CrossOver) or the `engine_bottle_create_fallback` call (built-in engine). The 96.1 replay cancels there.
   */
  abortDuring?: 'create'
}

type ReapScope = 'all' | 'idle-only' | 'observe'

type StepDef = (
  | {
      op: 'provision'
      /** The app the bottle belongs to: every other seeded bottle is its sibling. */
      appId: string
      args: ProvisionArgs
    }
  | { op: 'stop'; appId: string }
  | { op: 'killWineServer'; appId: string; timeoutMs: number }
  | {
      op: 'endSessionWith'
      appId: string
      bottleName: string | undefined
      runnerBinDir?: string
      timeoutMs: number
    }
  | {
      /** The real session-end kill: the registered engine's wineserver (DRM runner, pinned engine, hint, CrossOver). */
      op: 'endSession'
      appId: string
      bottleName: string | undefined
      timeoutMs: number
      engineHint?: { wineserverBin: string }
    }
  | { op: 'discard'; appId: string; bottleName: string }
  | {
      op: 'reap'
      appId: string
      bottleName: string
      scope: ReapScope
      graceMs?: number
    }
  | {
      op: 'settleSchedule'
      appId: string
      bottleName: string
      delayMs?: number
    }
  | { op: 'settleCancel'; appId: string }
  | {
      /** Virtual time passes (the case runs under fake timers): a settle that is due fires inside it. */
      op: 'advance'
      ms: number
    }
  | {
      op: 'redist'
      appId: string
      allowLogon?: boolean
      /** What `steambridge_redist_install` answers. */
      reply?: unknown
      /** The request rejects with this message instead of answering. */
      rejects?: string
    }
) & {
  /**
   * The apps whose bottle the step may legitimately name (default: its own `appId`; a step with no app names none).
   * Every other seeded bottle is a sibling that must stay unnamed and unchanged.
   */
  owns?: string[]
}

interface BottleCase {
  id: string
  tag: GateTag
  /** App ids whose per-game bottle is seeded in full (the sibling is every one but the step's app). */
  seed: string[]
  /** App ids whose bottle directory exists with no `cxbottle.conf`. */
  bare?: string[]
  /** The engine registered for an app before the steps run. */
  registered?: { appId: string; selection: EngineSelection }
  deps?: BottleDepsOptions
  /** Run under virtual timers (the settle cases). */
  virtualTimers?: boolean
  steps: StepDef[]
}

const ID = (name: string): string => `bottle_lifecycle--${name}`

const OWN_NAME = bridgeBottleNameOf(OWN)
const SIBLING_NAME = bridgeBottleNameOf(SIBLING)
const SHARED_IS_OWN: BottleDepsOptions = {
  settings: { wineCrossoverBottle: OWN_NAME } as Partial<GameSettings>
}
const NO_CROSSOVER: BottleDepsOptions = { engine: { crossoverBinDir: null } }
const REGISTERED_PINNED = { appId: OWN, selection: PINNED_SELECTION }

const provision = (args: Partial<ProvisionArgs> = {}): StepDef => ({
  op: 'provision',
  appId: OWN,
  args: { bottleName: OWN_NAME, ...args }
})
const stop = (appId: string = OWN): StepDef => ({ op: 'stop', appId })
const kill = (timeoutMs = 10_000, appId: string = OWN): StepDef => ({
  op: 'killWineServer',
  appId,
  timeoutMs
})
const endSession = (
  appId: string,
  bottleName: string | undefined,
  runnerBinDir?: string
): StepDef => ({
  op: 'endSessionWith',
  appId,
  bottleName,
  runnerBinDir,
  timeoutMs: 10_000
})

const endSessionReal = (
  appId: string,
  bottleName: string | undefined,
  engineHint?: { wineserverBin: string }
): StepDef => ({
  op: 'endSession',
  appId,
  bottleName,
  timeoutMs: 10_000,
  engineHint
})

const discard = (bottleName: string): StepDef => ({
  op: 'discard',
  appId: OWN,
  bottleName
})
const reap = (
  scope: ReapScope,
  graceMs?: number,
  bottleName: string = OWN_NAME
): StepDef => ({ op: 'reap', appId: OWN, bottleName, scope, graceMs })
const settle = (
  appId: string = OWN,
  bottleName: string = bridgeBottleNameOf(appId)
): StepDef => ({ op: 'settleSchedule', appId, bottleName })
const unsettle = (appId: string = OWN): StepDef => ({
  op: 'settleCancel',
  appId
})
/** Virtual time passes; `owns` are the apps a settle that fires inside it may name (none by default). */
const advance = (ms: number, owns: string[] = []): StepDef => ({
  op: 'advance',
  ms,
  owns
})
const redist = (
  reply: unknown,
  extra: { allowLogon?: boolean; rejects?: string } = {}
): StepDef => ({ op: 'redist', appId: OWN, reply, ...extra })

const REDIST_SETTLED = { status: 'settled', installed: [], failed: [] }
const KILL_REJECTS: BottleDepsOptions = {
  engine: {
    others: {
      [RUST_ENGINE_BOTTLE_KILL_WINESERVER]: () => {
        throw new Error('engine_bottle_kill_wineserver: scripted rejection')
      }
    }
  }
}
const REAP_REJECTS: BottleDepsOptions = {
  engine: {
    others: {
      [RUST_ENGINE_BOTTLE_REAP_SURVIVORS]: () => {
        throw new Error('engine_bottle_reap_survivors: scripted rejection')
      }
    }
  }
}
const reapReplies = (reply: unknown): BottleDepsOptions => ({
  engine: { others: { [RUST_ENGINE_BOTTLE_REAP_SURVIVORS]: () => reply } }
})
const WINEDEVICE = { pid: 4242, name: 'winedevice.exe' }

const CASES: BottleCase[] = [
  // ---- provision ----
  {
    id: ID('provision-creates-the-per-game-bottle'),
    tag: 'bottle-remove-sibling-untouched',
    seed: [SIBLING],
    steps: [provision()]
  },
  {
    id: ID('provision-reuses-an-existing-bottle'),
    tag: 'bottle-reuse',
    seed: [SIBLING, OWN],
    steps: [provision()]
  },
  {
    id: ID('provision-create-fails'),
    tag: 'none',
    seed: [SIBLING],
    deps: { spawn: { create: 'no-conf' } },
    steps: [provision()]
  },
  {
    id: ID('provision-create-fails-into-an-existing-directory'),
    tag: 'none',
    seed: [SIBLING],
    bare: [OWN],
    deps: { spawn: { create: 'no-conf' } },
    steps: [provision()]
  },
  {
    id: ID('provision-create-times-out'),
    tag: 'none',
    seed: [SIBLING],
    deps: { spawn: { create: 'times-out' } },
    steps: [provision({ createTimeoutMs: 120_000 })]
  },
  {
    id: ID('provision-create-throws'),
    tag: 'none',
    seed: [SIBLING],
    deps: { spawn: { create: 'throws' } },
    steps: [provision()]
  },
  {
    id: ID('provision-crossover-missing'),
    tag: 'none',
    seed: [SIBLING],
    deps: NO_CROSSOVER,
    steps: [provision()]
  },
  {
    id: ID('provision-refuses-a-foreign-name'),
    tag: 'none',
    seed: [SIBLING],
    steps: [provision({ bottleName: 'a/../b' })]
  },
  {
    id: ID('provision-refuses-a-non-crossover-wine-version'),
    tag: 'none',
    seed: [SIBLING],
    steps: [
      provision({
        wineVersion: {
          bin: '/fixed/gptk/bin/wine64',
          name: 'Game Porting Toolkit',
          type: 'toolkit'
        }
      })
    ]
  },
  {
    id: ID('provision-already-aborted'),
    tag: 'none',
    seed: [SIBLING],
    steps: [provision({ aborted: true })]
  },
  {
    id: ID('provision-cancelled-during-create'),
    tag: 'bottle-remove-sibling-untouched',
    seed: [SIBLING],
    steps: [provision({ abortDuring: 'create' })]
  },
  {
    id: ID('provision-fallback-cancelled-during-create'),
    tag: 'bottle-remove-sibling-untouched',
    seed: [SIBLING],
    steps: [
      provision({
        fallbackEngine: BUILTIN_ENGINE,
        fallbackPinId: 'wine-staging-fixture',
        abortDuring: 'create'
      })
    ]
  },
  {
    id: ID('provision-builtin-engine-selection'),
    tag: 'builtin-engine-selection',
    seed: [SIBLING],
    steps: [
      provision({
        fallbackEngine: BUILTIN_ENGINE,
        fallbackPinId: 'wine-staging-fixture'
      })
    ]
  },
  // ---- stop ----
  {
    id: ID('stop-own-bottle-stopped'),
    tag: 'bottle-remove-sibling-untouched',
    seed: [SIBLING, OWN],
    steps: [stop()]
  },
  {
    id: ID('stop-absent-bottle'),
    tag: 'none',
    seed: [SIBLING],
    steps: [stop()]
  },
  {
    id: ID('stop-refused-non-numeric-appid'),
    tag: 'none',
    seed: [SIBLING],
    steps: [stop('abc')]
  },
  {
    id: ID('stop-refused-protected-bottle'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: SHARED_IS_OWN,
    steps: [stop()]
  },
  {
    id: ID('stop-refused-stored-steam-bottle-name'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: { storedBottleName: OWN_NAME },
    steps: [stop()]
  },
  {
    id: ID('stop-wineserver-kill-fails'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: { spawn: { kill: 'throws' } },
    steps: [stop()]
  },
  {
    id: ID('stop-with-registered-builtin-engine'),
    tag: 'builtin-engine-selection',
    seed: [SIBLING, OWN],
    registered: REGISTERED_PINNED,
    steps: [stop()]
  },
  // ---- kill the registered engine's wineserver ----
  {
    id: ID('kill-for-registered-crossover-engine'),
    tag: 'none',
    seed: [SIBLING, OWN],
    registered: { appId: OWN, selection: CROSSOVER_SELECTION },
    steps: [kill()]
  },
  {
    id: ID('kill-for-registered-builtin-engine'),
    tag: 'builtin-engine-selection',
    seed: [SIBLING, OWN],
    registered: REGISTERED_PINNED,
    steps: [kill()]
  },
  {
    id: ID('kill-no-registered-engine'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [kill()]
  },
  {
    id: ID('kill-for-drm-runner'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: { drmRunnerBinDirs: { [OWN]: '/fixed/drm-runner/bin' } },
    steps: [kill()]
  },
  {
    id: ID('kill-no-crossover-installed'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: NO_CROSSOVER,
    steps: [kill()]
  },
  {
    id: ID('kill-refused-guard'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: SHARED_IS_OWN,
    steps: [kill()]
  },
  {
    id: ID('kill-15s-cap-passed-through'),
    tag: 'builtin-engine-selection',
    seed: [SIBLING, OWN],
    registered: REGISTERED_PINNED,
    steps: [kill(15_000)]
  },
  // ---- the session-end kill ----
  {
    id: ID('end-session-with-previous-runner-bin-dir'),
    tag: 'bottle-remove-sibling-untouched',
    seed: [SIBLING, OWN],
    steps: [endSession(OWN, OWN_NAME, '/fixed/previous-runner/bin')]
  },
  {
    id: ID('end-session-stock-crossover'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [endSession(OWN, OWN_NAME)]
  },
  {
    id: ID('end-session-wrong-bottle-name-refused'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [endSession(OWN, SIBLING_NAME)]
  },
  {
    id: ID('end-session-no-bottle-name'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [endSession(OWN, undefined)]
  },
  {
    id: ID('end-session-no-bottle-dir'),
    tag: 'none',
    seed: [SIBLING],
    steps: [endSession(OWN, OWN_NAME)]
  },
  {
    id: ID('end-session-refused-protected-bottle'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: SHARED_IS_OWN,
    steps: [endSession(OWN, OWN_NAME)]
  },
  // ---- the session-end kill with the engine registered for the game ----
  {
    id: ID('end-session-kills-with-the-registered-engine'),
    tag: 'builtin-engine-selection',
    seed: [SIBLING, OWN],
    registered: REGISTERED_PINNED,
    steps: [endSessionReal(OWN, OWN_NAME)]
  },
  {
    id: ID('end-session-no-registered-engine'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [endSessionReal(OWN, OWN_NAME)]
  },
  {
    id: ID('end-session-registered-drm-runner'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: { drmRunnerBinDirs: { [OWN]: '/fixed/drm-runner/bin' } },
    steps: [endSessionReal(OWN, OWN_NAME)]
  },
  {
    id: ID('end-session-unusable-engine-hint-falls-back'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [
      endSessionReal(OWN, OWN_NAME, {
        wineserverBin: '/fixed/missing/wineserver'
      })
    ]
  },
  {
    id: ID('end-session-kill-rejects-answers-false'),
    tag: 'builtin-engine-selection',
    seed: [SIBLING, OWN],
    registered: REGISTERED_PINNED,
    deps: KILL_REJECTS,
    steps: [endSessionReal(OWN, OWN_NAME)]
  },
  // ---- discard a bottle this install created ----
  {
    id: ID('discard-new-bottle-removes-only-its-own'),
    tag: 'bottle-remove-sibling-untouched',
    seed: [SIBLING, OWN],
    steps: [discard(OWN_NAME)]
  },
  {
    id: ID('discard-after-provision-removes-what-it-created'),
    tag: 'bottle-remove-sibling-untouched',
    seed: [SIBLING],
    steps: [provision(), discard(OWN_NAME)]
  },
  {
    id: ID('discard-refused-foreign-name'),
    tag: 'bottle-remove-sibling-untouched',
    seed: [SIBLING, OWN],
    steps: [discard('a/../b')]
  },
  // ---- reap what a bottle's session left behind ----
  {
    id: ID('reap-survivors-reaped'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: reapReplies({
      found: [WINEDEVICE],
      terminated: 0,
      killed: 1,
      kept: []
    }),
    steps: [reap('all')]
  },
  {
    id: ID('reap-nothing-to-reap'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [reap('idle-only', 2_000)]
  },
  {
    id: ID('reap-idle-only-keeps-a-member-that-is-not-wine-plumbing'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: reapReplies({
      found: [WINEDEVICE, { pid: 4243, name: 'Game.exe' }],
      terminated: 0,
      killed: 0,
      kept: ['Game.exe']
    }),
    steps: [reap('idle-only')]
  },
  {
    id: ID('reap-short-reply-fills-the-counts'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: reapReplies({ found: [WINEDEVICE] }),
    steps: [reap('observe')]
  },
  {
    id: ID('reap-reply-that-is-not-a-report-answers-undefined'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: reapReplies(null),
    steps: [reap('all')]
  },
  {
    id: ID('reap-engine-rejects'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: REAP_REJECTS,
    steps: [reap('all')]
  },
  // ---- the exit settle (virtual time; 6 s past the game's own exit) ----
  {
    id: ID('settle-fires-after-6s'),
    tag: 'none',
    seed: [SIBLING, OWN],
    virtualTimers: true,
    steps: [settle(), advance(5_999), advance(1, [OWN])]
  },
  {
    id: ID('settle-cancelled-by-a-new-launch'),
    tag: 'launch-verified-relaunch',
    seed: [SIBLING, OWN],
    virtualTimers: true,
    steps: [settle(), advance(3_000), unsettle(), advance(10_000)]
  },
  {
    id: ID('settle-cancel-nothing-pending'),
    tag: 'none',
    seed: [SIBLING, OWN],
    virtualTimers: true,
    steps: [unsettle(), advance(10_000)]
  },
  {
    id: ID('settle-reschedule-replaces-the-pending-one'),
    tag: 'none',
    seed: [SIBLING, OWN],
    virtualTimers: true,
    steps: [
      settle(),
      advance(4_000),
      settle(),
      advance(5_999),
      advance(1, [OWN])
    ]
  },
  {
    id: ID('settle-two-apps-independent'),
    tag: 'two-games-at-once',
    seed: [OWN, SIBLING],
    virtualTimers: true,
    steps: [
      settle(OWN),
      advance(1_000),
      settle(SIBLING),
      unsettle(OWN),
      // 6 s after the first schedule: the cancelled one does not fire, the other app's settle is not yet due.
      advance(5_000),
      advance(1_000, [SIBLING])
    ]
  },
  {
    id: ID('settle-two-apps-each-fires-on-its-own-clock'),
    tag: 'two-games-at-once',
    seed: [OWN, SIBLING],
    virtualTimers: true,
    steps: [
      settle(OWN),
      advance(2_000),
      settle(SIBLING),
      advance(4_000, [OWN]),
      advance(2_000, [SIBLING])
    ]
  },
  {
    id: ID('settle-refused-not-its-own-bottle'),
    tag: 'none',
    seed: [SIBLING, OWN],
    virtualTimers: true,
    steps: [settle(OWN, SIBLING_NAME), advance(6_000)]
  },
  {
    id: ID('settle-reap-failure-is-a-warning'),
    tag: 'none',
    seed: [SIBLING, OWN],
    virtualTimers: true,
    deps: REAP_REJECTS,
    steps: [settle(), advance(6_000, [OWN])]
  },
  // ---- the shared-redist adapter ----
  {
    id: ID('redist-adapter-settled'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [
      redist(
        { status: 'settled', installed: ['228990'], failed: [] },
        { allowLogon: true }
      )
    ]
  },
  {
    id: ID('redist-adapter-skipped'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [redist({ status: 'skipped', installed: [], failed: [] })]
  },
  {
    id: ID('redist-adapter-cancelled'),
    tag: 'stop-mid-install',
    seed: [SIBLING, OWN],
    steps: [redist({ status: 'cancelled', installed: [], failed: [] })]
  },
  {
    id: ID('redist-adapter-offline-is-a-warning'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [redist({ status: 'offline', installed: [], failed: ['228990'] })]
  },
  {
    id: ID('redist-adapter-bad-reply-fails-closed-to-unsettled'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [redist({ status: 'aborted' })]
  },
  {
    id: ID('redist-adapter-rejects-launch-carries-on'),
    tag: 'none',
    seed: [SIBLING, OWN],
    steps: [
      redist(undefined, {
        rejects: 'steambridge:not-ready the shell has not booted'
      })
    ]
  },
  {
    id: ID('redist-adapter-with-a-drm-runner-names-its-wineserver-dir'),
    tag: 'none',
    seed: [SIBLING, OWN],
    deps: { drmRunnerBinDirs: { [OWN]: '/fixed/drm-runner/bin' } },
    steps: [redist(REDIST_SETTLED)]
  },
  // ---- ids that share a prefix: each is addressed only by its own exact name ----
  {
    id: ID('stop-prefix-sharing-ids'),
    tag: 'bottle-remove-sibling-untouched',
    seed: ['2060', '206060'],
    steps: [stop('2060'), stop('206060')]
  },
  {
    id: ID('end-session-prefix-sharing-ids'),
    tag: 'bottle-remove-sibling-untouched',
    seed: ['2060', '206060'],
    steps: [
      endSession('2060', bridgeBottleNameOf('2060')),
      endSession('206060', bridgeBottleNameOf('206060'))
    ]
  }
]

const CASE_IDS = CASES.map((c) => c.id)

/** A plain, JSON-safe copy (`undefined` becomes `null`). */
const plain = (value: unknown): unknown =>
  value === undefined ? null : (JSON.parse(JSON.stringify(value)) as unknown)

/** The fallback creation's cancel id is a fresh UUID per call: it is `<CANCEL-ID>` in a recording. */
const scrub = <T>(value: T): T =>
  JSON.parse(
    (JSON.stringify(value) ?? 'null').replace(
      /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g,
      '<CANCEL-ID>'
    )
  ) as T

/** The apps whose bottle a step may name: `owns`, else its own app, else (a bare clock advance) none. */
function ownAppsOf(step: StepDef): string[] {
  if (step.owns) return step.owns
  return 'appId' in step ? [step.appId] : []
}

/** The bottle names a step may name: the name it was handed, else the per-game bottle of each app it owns. */
function ownNamesOf(step: StepDef): string[] {
  if (step.op === 'provision') return [step.args.bottleName]
  if (step.op === 'discard') return [step.bottleName]
  return ownAppsOf(step)
    .filter((id) => /^[0-9]+$/.test(id))
    .map(bridgeBottleNameOf)
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: BottleCase
): Promise<{ seedFiles: Record<string, string>; steps: GoldenStep[] }> {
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
    const seedFiles = {
      ...seedBridgeBottles(p, def.seed),
      ...Object.assign(
        {},
        ...(def.bare ?? []).map((id) => seedBareBottleDir(p, id))
      )
    }
    if (def.registered) {
      engineSelectionView.apply(def.registered.appId, def.registered.selection)
    }
    const logs = captureBottleLogs({
      info: logInfo,
      warn: logWarning,
      error: logError
    })
    // The controller of the step that aborts its own creation; the rig hooks fire it from inside the engine's reply.
    const creating: { controller?: AbortController } = {}
    const abortCreating = (): boolean => {
      creating.controller?.abort()
      return creating.controller !== undefined
    }
    const { deps, prefixes } = createBottleDeps(p, {
      ...def.deps,
      spawn: { ...def.deps?.spawn, onCreate: abortCreating },
      engine: { ...def.deps?.engine, onCreateFallback: abortCreating }
    })
    const root = bottlesRootOf(p.home)
    const digestOf = (appIds: string[]): Record<string, string[]> =>
      Object.fromEntries(
        appIds.map((id) => [
          bridgeBottleNameOf(id),
          treeDigest(join(root, bridgeBottleNameOf(id)))
        ])
      )

    if (def.virtualTimers) useBottleVirtualTimers()
    const settles = createBottleSettles()
    const steps: GoldenStep[] = []
    for (const stepDef of def.steps) {
      const owned = ownAppsOf(stepDef)
      const siblings = def.seed
        .concat(def.bare ?? [])
        .filter((id) => !owned.includes(id))
      const before = digestOf(siblings)
      prefixes.length = 0
      let answer: unknown
      let input: unknown
      if (stepDef.op === 'provision') {
        const { aborted, abortDuring, ...args } = stepDef.args
        input = {
          appId: stepDef.appId,
          ...stepDef.args,
          facts: {
            hintWineBins: deps.steamBottle.persistedWineBins(),
            fallbackSettings: deps.config.getSettings()
          }
        }
        creating.controller = abortDuring ? new AbortController() : undefined
        answer = await provisionBridgeBottle(deps as never, {
          ...args,
          ...(aborted ? { signal: AbortSignal.abort() } : {}),
          ...(creating.controller ? { signal: creating.controller.signal } : {})
        })
        creating.controller = undefined
      } else if (stepDef.op === 'stop') {
        input = {
          appId: stepDef.appId,
          facts: bridgeBottleFacts(deps, stepDef.appId)
        }
        answer = await stopPerGameBridgeBottle(deps, stepDef.appId)
      } else if (stepDef.op === 'killWineServer') {
        input = {
          appId: stepDef.appId,
          timeoutMs: stepDef.timeoutMs,
          facts: bridgeBottleFacts(deps, stepDef.appId)
        }
        answer = await killBridgeBottleWineServer(
          deps,
          stepDef.appId,
          stepDef.timeoutMs
        )
      } else if (stepDef.op === 'discard') {
        input = { appId: stepDef.appId, bottleName: stepDef.bottleName }
        answer = await discardNewBridgeBottle(deps, stepDef.bottleName)
      } else if (stepDef.op === 'reap') {
        input = {
          appId: stepDef.appId,
          bottleName: stepDef.bottleName,
          scope: stepDef.scope,
          graceMs: stepDef.graceMs ?? null
        }
        answer = await reapBottleSurvivors(deps, stepDef.bottleName, {
          scope: stepDef.scope,
          graceMs: stepDef.graceMs
        })
      } else if (stepDef.op === 'settleSchedule') {
        input = {
          appId: stepDef.appId,
          bottleName: stepDef.bottleName,
          delayMs: stepDef.delayMs ?? null
        }
        answer = settles.schedule(
          deps,
          stepDef.appId,
          stepDef.bottleName,
          stepDef.delayMs
        )
      } else if (stepDef.op === 'settleCancel') {
        input = { appId: stepDef.appId }
        answer = await settles.cancel(stepDef.appId)
      } else if (stepDef.op === 'advance') {
        input = { ms: stepDef.ms }
        await advanceBottleTime(stepDef.ms)
        answer = null
      } else if (stepDef.op === 'redist') {
        input = {
          appId: stepDef.appId,
          bottleSettings: {
            wineCrossoverBottle: bridgeBottleNameOf(stepDef.appId)
          },
          allowLogon: stepDef.allowLogon ?? null,
          facts: bridgeBottleFacts(deps, stepDef.appId)
        }
        p.scriptRust(RUST_STEAMBRIDGE_REDIST_INSTALL, () => {
          if (stepDef.rejects !== undefined) throw new Error(stepDef.rejects)
          return stepDef.reply
        })
        answer = await installBridgeSharedRedists(
          deps,
          stepDef.appId,
          {
            wineCrossoverBottle: bridgeBottleNameOf(stepDef.appId)
          } as GameSettings,
          stepDef.allowLogon === undefined
            ? undefined
            : { allowLogon: stepDef.allowLogon }
        )
      } else if (stepDef.op === 'endSession') {
        input = {
          appId: stepDef.appId,
          bottleName: stepDef.bottleName ?? null,
          engineHint: stepDef.engineHint ?? null,
          timeoutMs: stepDef.timeoutMs,
          facts: bridgeBottleFacts(deps, stepDef.appId)
        }
        answer = await endPerGameBridgeBottleSession(
          deps,
          stepDef.appId,
          stepDef.bottleName,
          stepDef.timeoutMs,
          stepDef.engineHint
        )
      } else {
        input = {
          appId: stepDef.appId,
          bottleName: stepDef.bottleName ?? null,
          runnerBinDir: stepDef.runnerBinDir ?? null,
          timeoutMs: stepDef.timeoutMs,
          facts: bridgeBottleFacts(deps, stepDef.appId)
        }
        answer = await endPerGameBridgeBottleSessionWith(
          deps,
          stepDef.appId,
          stepDef.bottleName,
          stepDef.runnerBinDir,
          stepDef.timeoutMs
        )
      }
      const after = digestOf(siblings)
      const step = recordStep(p, stepDef.op, input, {})
      const bottlesNamed = bottleNamesTouched(step, prefixes)
      step.result = {
        answer: plain(answer),
        bottlesNamed,
        wineprefixes: [...prefixes],
        logs: logs.take(),
        siblingDigestBefore: before,
        siblingDigestAfter: after
      }

      // T-96-25: no sibling is named or changed, and nothing but the step's own bottle is named.
      expect(after).toEqual(before)
      const allowed = ownNamesOf(stepDef)
      for (const named of bottlesNamed) expect(allowed).toContain(named)
      for (const sibling of siblings) {
        expect(bottlesNamed).not.toContain(bridgeBottleNameOf(sibling))
      }
      steps.push(scrub(step))
    }
    return { seedFiles, steps }
  } finally {
    engineSelectionView.reset()
    Object.defineProperty(process, 'platform', platformDescriptor)
    if (savedSwitch === undefined) delete process.env[SWITCH]
    else process.env[SWITCH] = savedSwitch
    if (savedRoot === undefined) delete process.env.GAMELIB_STEAM_ROOT_DEFAULT
    else process.env.GAMELIB_STEAM_ROOT_DEFAULT = savedRoot
  }
}

describe('steam bridge oracle: bottle_lifecycle', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seedFiles, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      expect(recorded).not.toContain('/Users/')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          seed: { files: seedFiles },
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, BOTTLE_LIFECYCLE_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, BOTTLE_LIFECYCLE_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, BOTTLE_LIFECYCLE_FLOOR)
  })
})
