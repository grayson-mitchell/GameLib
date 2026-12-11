/**
 * The bottled-Steam launch oracle (Phase 96.3-01): the `bottled_launch` golden family the 96.3 Rust launch is held to
 * (record before port, 95.3 Pitfall 1). It drives the real `tellBottledSteamToLaunch` with the real
 * `createBottleProcessMonitors` and `createBottledSteamRaiser` over a fake HOME holding a `GameLibSteam` bottle
 * (`bottledRig.ts`).
 *
 * Nothing real runs (T-96.3-01): no wine, no `ps`, no `osascript`. The wine command is a recorder, the process listing and
 * the raise script's answers are queues a case scripts, an unscripted spawn rejects by name and fails the case, and every
 * sleep runs on the profile's fake clock.
 *
 * A step is one of `play` (calls `tellBottledSteamToLaunch`), `tick` (the clock moves one 1,500 ms cadence `times`
 * times, one scripted `ps` poll and any `osascript` answers consumed along the way), `advance` (the clock moves `ms`,
 * `times` times: the raise loop's own sleeps, 1,500 ms and 2,500 ms) and `installer` (the exported `raiseInstallerWindow`
 * with the provision context, so the installer script is recorded verbatim). Each step records its input, the answer, the
 * ordered timeline (status frames with channel and payload, the wine command with its parts, options and the composed
 * settings, the `ps` and `osascript` spawns with the script text and the answer, `hide` and the window raise, each with
 * the virtual time), the monitor phase, the bottle row's keys and every `backend/logger` line. A case also records its
 * seed (the bottle row, the object `config.getSettings()` answered, the library entry and the files in the bottle), so a
 * Rust replay seeds its ports from the golden alone.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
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
  BOTTLED_APP,
  BOTTLED_TICK_MS,
  BOTTLED_UNRELATED,
  bottledGameLine,
  createBottledRig,
  type BottledListingEntry,
  type BottledOsascriptAnswer,
  type BottledRig,
  type BottledRigOptions
} from 'backend/testUtils/steamBridgeOracle/bottledRig'
import {
  raiseInstallerWindow,
  tellBottledSteamToLaunch
} from 'backend/storeManagers/steam/bottledSteam'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  getRunnerLogWriter: jest.fn().mockReturnValue({}),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

const FAMILY = 'bottled_launch'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const BOTTLED_LAUNCH_FLOOR = 9

type Op = 'play' | 'tick' | 'advance' | 'installer'

interface StepDef {
  op: Op
  /** `installer`: the context the exported `raiseInstallerWindow` is called with. */
  context?: string
  /** `play`: the appId (default the bottled app). */
  appId?: string
  /** `tick`, `advance`: one scripted `ps` poll per entry, consumed as the clock moves. */
  ps?: BottledListingEntry[]
  /** `tick`, `advance`: the `osascript` answers the raise loop's attempts consume. */
  osascript?: BottledOsascriptAnswer[]
  /** `advance`: the clock move per repetition. `tick`: always one cadence. */
  ms?: number
  /** The repetitions of the clock move (default 1). */
  times?: number
}

interface BottledCase {
  id: string
  tag: GateTag
  options?: BottledRigOptions
  steps: StepDef[]
}

const ID = (name: string): string => `bottled_launch--${name}`

const play = (appId?: string): StepDef => ({
  op: 'play',
  ...(appId !== undefined ? { appId } : {})
})
const tick = (
  ps: BottledListingEntry[] = [],
  osascript: BottledOsascriptAnswer[] = [],
  times = 1
): StepDef => ({ op: 'tick', ps, osascript, times })

const advance = (
  ms: number,
  osascript: BottledOsascriptAnswer[] = [],
  times = 1
): StepDef => ({ op: 'advance', ms, osascript, times })

const ps = (...lines: string[]): BottledListingEntry => ({ ps: lines })

const GAME_UP = ps(BOTTLED_UNRELATED, bottledGameLine(4242))

const CASES: BottledCase[] = [
  // ---- the tracer: one Play from `launching` to the game's exit ----
  {
    id: ID('launch-plays-and-ends'),
    tag: 'bottled-relaunch',
    steps: [
      play(),
      // The first poll and the raise loop's first attempt: no game yet, no window yet.
      tick([ps(BOTTLED_UNRELATED)], ['none']),
      // The game's process appears: `playing`, the window raise, and the loop's own hit.
      tick([GAME_UP], ['Game.exe pid=4242']),
      tick([GAME_UP]),
      // The settle re-raise (2,500 ms after the hit) and the game's exit land on the same cadence.
      tick([ps(BOTTLED_UNRELATED)], ['Game.exe pid=4242']),
      // Done: nothing polls and nothing raises any more (an unscripted spawn would fail the case).
      tick()
    ]
  },
  // ---- the refusals: nothing is spawned, no frame is pushed ----
  {
    id: ID('non-numeric-appid-refused'),
    tag: 'none',
    steps: [play('abc')]
  },
  {
    // `cxbottle.conf` is there but the Steam client never finished installing: not ready, so nothing is dispatched.
    id: ID('bottle-not-ready-refused'),
    tag: 'none',
    options: { steamExe: false },
    steps: [play()]
  },
  // ---- the arms of the dispatch ----
  {
    // No `install_path` for the app: a warning and no monitor (so no `launching` frame), but the command still runs and
    // the game-window raise loop still polls.
    id: ID('no-install-path-launches-without-monitor'),
    tag: 'none',
    options: { library: false },
    steps: [play(), tick([], ['none'])]
  },
  {
    // A rejected wine command stops the monitor (its `done` frame) and answers `error`; the raise loop, which is not tied
    // to the command, keeps polling and no `ps` poll is made any more.
    id: ID('wine-command-rejects-stops-monitor'),
    tag: 'none',
    options: { wineRejects: 'wine exploded' },
    steps: [play(), tick([], ['none'])]
  },
  {
    id: ID('custom-bottle-name'),
    tag: 'none',
    options: { bottleName: 'MySteam' },
    steps: [play()]
  },
  // ---- the raise loop (no monitor, so the loop's own cadence is the only clock) ----
  {
    // The first attempt misses, the second hits, and one more call lands 2,500 ms after the hit; then it is over.
    id: ID('raise-hits-then-reraises'),
    tag: 'bottled-relaunch',
    options: { library: false },
    steps: [
      play(),
      advance(BOTTLED_TICK_MS, ['none']),
      advance(BOTTLED_TICK_MS, ['Game.exe pid=4242']),
      advance(2500, ['Game.exe pid=4242']),
      advance(BOTTLED_TICK_MS)
    ]
  },
  {
    // Twelve misses 1,500 ms apart and then `hide`; nothing runs after it.
    id: ID('raise-misses-and-hides'),
    tag: 'none',
    options: { library: false },
    steps: [
      play(),
      advance(
        BOTTLED_TICK_MS,
        Array.from({ length: 12 }, () => 'none'),
        12
      ),
      advance(BOTTLED_TICK_MS)
    ]
  },
  {
    // The installer window's script, through the exported function with the provision context (the provision recorder
    // replays it): one hit, then the settle re-raise.
    id: ID('installer-raise-script'),
    tag: 'none',
    options: { library: false },
    steps: [
      { op: 'installer', context: 'provision-SteamSetup' },
      advance(BOTTLED_TICK_MS, ['SteamSetup.exe pid=3100']),
      advance(2500, ['SteamSetup.exe pid=3100'])
    ]
  }
]

const ALL_CASES = CASES
const CASE_IDS = ALL_CASES.map((c) => c.id)

/** The wine, spawn and frame effects a step recorded must not carry the machine that recorded them. */
function assertNoUnscripted(
  rig: BottledRig,
  def: BottledCase,
  op: string
): void {
  const violations = rig.takeViolations()
  if (violations.length > 0) {
    throw new Error(
      `${def.id}: ${op} made unscripted spawn(s): ${violations.join('; ')}`
    )
  }
  const pending = rig.pending()
  if (pending !== '') {
    throw new Error(
      `${def.id}: scripted answer(s) were never consumed after ${op}: ${pending}`
    )
  }
}

async function runCase(
  p: SteamBridgeOracleProfile,
  def: BottledCase
): Promise<{ seed: ReturnType<typeof seedOf>; steps: GoldenStep[] }> {
  const rig = createBottledRig(p, def.options)
  try {
    const steps: GoldenStep[] = []
    for (const stepDef of def.steps) {
      let input: Record<string, unknown> = {}
      let extra: Record<string, unknown> = {}
      const appId = stepDef.appId ?? BOTTLED_APP
      if (stepDef.op === 'installer') {
        const context = stepDef.context ?? 'provision-SteamSetup'
        input = { context }
        void raiseInstallerWindow(rig.deps, context)
        await rig.flush()
      } else if (stepDef.op === 'play') {
        input = { appId }
        extra = { answer: await tellBottledSteamToLaunch(rig.deps, appId) }
        await rig.flush()
      } else {
        const ms = stepDef.op === 'tick' ? BOTTLED_TICK_MS : (stepDef.ms ?? 0)
        const times = stepDef.times ?? 1
        input = {
          ms,
          times,
          ps: stepDef.ps ?? [],
          osascript: stepDef.osascript ?? []
        }
        rig.pushPs(...(stepDef.ps ?? []))
        rig.pushOsascript(...(stepDef.osascript ?? []))
        for (let i = 0; i < times; i++) await rig.advance(ms)
      }
      assertNoUnscripted(rig, def, stepDef.op)
      steps.push(
        recordStep(p, stepDef.op, input, {
          ...extra,
          monitor: rig.monitors.getBottleProcessMonitorPhase(appId),
          bottleStore: rig.bottleStore(),
          events: rig.takeEvents(),
          logs: rig.takeLogs()
        })
      )
    }
    return { seed: seedOf(rig), steps }
  } finally {
    rig.dispose()
  }
}

/** The golden's seed of a rig. */
function seedOf(rig: BottledRig): BottledRig['seed'] {
  return rig.seed
}

describe('steam bridge oracle: bottled_launch', () => {
  it.each(ALL_CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile(async (p) => {
      const { seed, steps } = await runCase(p, def)
      const recorded = JSON.stringify(steps)
      // The goldens carry the profile root as `<HOME>` and nothing of the machine that recorded them (T-96.3-02).
      expect(recorded).not.toContain(p.home)
      expect(recorded).not.toContain('/Users/')
      writeOrCompareGolden(
        FAMILY,
        def.id,
        goldenCase(p, {
          family: FAMILY,
          case: def.id,
          tag: def.tag,
          seed,
          steps
        }),
        MODE
      )
    })
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, BOTTLED_LAUNCH_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, BOTTLED_LAUNCH_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, BOTTLED_LAUNCH_FLOOR)
  })
})
