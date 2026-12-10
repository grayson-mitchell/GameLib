/**
 * The per-game bridge bottle lifecycle oracle (Phase 96-11): the `bottle_lifecycle` golden family the 96.1 Rust
 * port is held to (record before port, 95.3 Pitfall 1). It drives the real `provisionBridgeBottle`,
 * `stopPerGameBridgeBottle`, `killBridgeBottleWineServer` and `endPerGameBridgeBottleSessionWith` over a fake HOME that
 * holds the app's own bottle and at least one sibling `GameLibSteamBridge-<otherId>` bottle.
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
  endPerGameBridgeBottleSession,
  endPerGameBridgeBottleSessionWith,
  killBridgeBottleWineServer,
  provisionBridgeBottle,
  stopPerGameBridgeBottle
} from 'backend/storeManagers/steam/bridgeBottleLifecycle'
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
  bottleNamesTouched,
  bottlesRootOf,
  bridgeBottleNameOf,
  captureBottleLogs,
  createBottleDeps,
  seedBareBottleDir,
  seedBridgeBottles,
  treeDigest,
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
const BOTTLE_LIFECYCLE_FLOOR = 33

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
}

type StepDef =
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

/** The own bottle's name a step addresses, or `undefined` when its argument is not a bottle of the app at all. */
function ownNameOf(step: StepDef): string | undefined {
  if (step.op === 'provision') return step.args.bottleName
  return /^[0-9]+$/.test(step.appId)
    ? bridgeBottleNameOf(step.appId)
    : undefined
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
    const { deps, prefixes } = createBottleDeps(p, def.deps)
    const root = bottlesRootOf(p.home)
    const digestOf = (appIds: string[]): Record<string, string[]> =>
      Object.fromEntries(
        appIds.map((id) => [
          bridgeBottleNameOf(id),
          treeDigest(join(root, bridgeBottleNameOf(id)))
        ])
      )

    const steps: GoldenStep[] = []
    for (const stepDef of def.steps) {
      const siblings = def.seed
        .concat(def.bare ?? [])
        .filter((id) => id !== stepDef.appId)
      const before = digestOf(siblings)
      prefixes.length = 0
      let answer: unknown
      let input: unknown
      if (stepDef.op === 'provision') {
        const { aborted, ...args } = stepDef.args
        input = { appId: stepDef.appId, ...stepDef.args }
        answer = await provisionBridgeBottle(deps as never, {
          ...args,
          ...(aborted ? { signal: AbortSignal.abort() } : {})
        })
      } else if (stepDef.op === 'stop') {
        input = { appId: stepDef.appId }
        answer = await stopPerGameBridgeBottle(deps, stepDef.appId)
      } else if (stepDef.op === 'killWineServer') {
        input = { appId: stepDef.appId, timeoutMs: stepDef.timeoutMs }
        answer = await killBridgeBottleWineServer(
          deps,
          stepDef.appId,
          stepDef.timeoutMs
        )
      } else if (stepDef.op === 'endSession') {
        input = {
          appId: stepDef.appId,
          bottleName: stepDef.bottleName ?? null,
          engineHint: stepDef.engineHint ?? null,
          timeoutMs: stepDef.timeoutMs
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
          timeoutMs: stepDef.timeoutMs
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
      const own = ownNameOf(stepDef)
      for (const named of bottlesNamed) expect(named).toBe(own)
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
