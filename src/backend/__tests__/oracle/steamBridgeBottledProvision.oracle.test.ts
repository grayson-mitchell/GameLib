/**
 * The bottled-Steam setup oracle (Phase 96.3-07): the `bottled_provision` golden family the 96.3 Rust provision is held to
 * (record before port, 95.3 Pitfall 1). It drives the real `provisionBottle` over the bottled rig (`bottledRig.ts`): the real
 * bottle helpers, the real setup-payload memory, the real raiser on the profile's fake clock, and a fake HOME in which the
 * bottle starts as the case seeds it (by default, nowhere).
 *
 * Nothing real runs (T-96.3-18): `cxbottle`, `wineserver` and `osascript` are scripted spawns, the download and the Wine
 * check are `jest.mock` fakes of `backend/utils` `downloadFile` and `backend/launchAdapters` `checkWineBeforeLaunch` that
 * the rig drives from the case, the two Rust engine calls (`engine_cx_resolve_bin_dir`, `engine_bottle_reap_survivors`) are
 * scripted queues, and the wine command is a recorder. A call a case did not script rejects by name and fails the case.
 *
 * A step is `provision` (calls `provisionBottle` with the case's opts, the answers the step scripts queued first) or
 * `advance` (the clock moves `ms`, `times` times: the installer raise loop's own sleeps, 1,500 ms and 2,500 ms). Each step
 * records its input, the answer, the ordered timeline (the bottle row's writes, the Rust calls with their arguments, the
 * spawns with argv and the `WINEPREFIX` / `CX_ROOT` they set, the status frames with channel and payload, the download, the
 * Wine check with the composed settings handed to it, the wine command with its parts, options and settings, the
 * `osascript` raise with its script and answer, `hide`, each with the virtual time), the bottle row's keys, every
 * `backend/logger` line, and the files created and removed. A case also records its seed, so a Rust replay seeds its ports
 * from the golden alone.
 *
 * `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript (write mode exists here, never from Rust); the default
 * run recomputes and compares byte for byte.
 */
import { downloadFile } from 'backend/utils'
import { checkWineBeforeLaunch } from 'backend/launchAdapters'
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
  BOTTLED_CROSSOVER_BIN_DIR,
  BOTTLED_TICK_MS,
  createBottledRig,
  type BottledOsascriptAnswer,
  type BottledProvisionAnswers,
  type BottledRig,
  type BottledRigOptions
} from 'backend/testUtils/steamBridgeOracle/bottledRig'
import { provisionBottle } from 'backend/storeManagers/steam/provisionBottle'
import { DEFAULT_STEAM_BOTTLE_NAME } from 'backend/storeManagers/steam/constants'

jest.mock('backend/logger', () => ({
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  getRunnerLogWriter: jest.fn().mockReturnValue({}),
  LogPrefix: new Proxy({}, { get: (_target, key) => String(key) })
}))

// The two modules `provisionBottle` reaches the network and the Wine recovery through: recording fakes the rig drives from
// the case (no download, no Wine check ever runs for real).
jest.mock('backend/utils', () => ({
  ...jest.requireActual<Record<string, unknown>>('backend/utils'),
  downloadFile: jest.fn()
}))
jest.mock('backend/launchAdapters', () => ({
  ...jest.requireActual<Record<string, unknown>>('backend/launchAdapters'),
  checkWineBeforeLaunch: jest.fn()
}))

const FAMILY = 'bottled_provision'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const BOTTLED_PROVISION_FLOOR = 16

type Op = 'provision' | 'advance'

interface StepDef {
  op: Op
  /** `provision`: the opts `provisionBottle` is called with (`<HOME>` allowed inside a wine installation). */
  opts?: { bottleName?: string; wineVersion?: Record<string, unknown> }
  /** `provision`: the answers this setup's Rust calls, spawns, downloads and Wine checks consume. */
  answers?: BottledProvisionAnswers
  /** `advance`: the `osascript` answers the raise loop's attempts consume. */
  osascript?: BottledOsascriptAnswer[]
  /** `advance`: the clock move per repetition. */
  ms?: number
  /** The repetitions of the clock move (default 1). */
  times?: number
}

interface ProvisionCase {
  id: string
  tag: GateTag
  options?: BottledRigOptions
  steps: StepDef[]
}

const ID = (name: string): string => `bottled_provision--${name}`

const BOTTLES = 'Library/Application Support/CrossOver/Bottles'
const BOTTLE = DEFAULT_STEAM_BOTTLE_NAME

/** A bottle's `cxbottle.conf` of the given prefix architecture, as a `<HOME>`-relative seed. */
const confFile = (
  arch: 'win32' | 'win64',
  bottle: string = BOTTLE
): Record<string, string> => ({
  [`${BOTTLES}/${bottle}/cxbottle.conf`]: `[Bottle]\n"WineArch" = "${arch}"\n`
})

/** The bottled Steam client of a win64 prefix. */
const steamExeFile = (bottle: string = BOTTLE): Record<string, string> => ({
  [`${BOTTLES}/${bottle}/drive_c/Program Files (x86)/Steam/steam.exe`]:
    'MZ steam'
})

/** The Steam client of a win32 prefix (no `Program Files (x86)`). */
const steamExe32File = (bottle: string = BOTTLE): Record<string, string> => ({
  [`${BOTTLES}/${bottle}/drive_c/Program Files/Steam/steam.exe`]: 'MZ steam'
})

/** The CrossOver wine the row, the options and the check name (its `bin` inside the fake HOME). */
const CX_WINE = {
  bin: `${BOTTLED_CROSSOVER_BIN_DIR}/wine`,
  name: 'CrossOver 25.0',
  type: 'crossover',
  wineserver: `${BOTTLED_CROSSOVER_BIN_DIR}/wineserver`
}

/** The row a set-up bottle leaves: its name, the bottle the wine runs in, the CrossOver wine. */
const READY_ROW = {
  bottleName: BOTTLE,
  wineCrossoverBottle: BOTTLE,
  wineVersion: CX_WINE
}

const NO_REAP = { found: [], terminated: 0, killed: 0, kept: [] }

/** A download that reports two progress frames and leaves the installer. */
const GOOD_DOWNLOAD = {
  progress: [
    [1048576, 524288, 50],
    [2097152, 1048576, 100]
  ] as Array<[number, number, number]>
}

const provision = (
  answers: BottledProvisionAnswers,
  opts?: StepDef['opts']
): StepDef => ({
  op: 'provision',
  ...(opts !== undefined ? { opts } : {}),
  answers
})

const advance = (
  ms: number,
  osascript: BottledOsascriptAnswer[] = [],
  times = 1
): StepDef => ({ op: 'advance', ms, osascript, times })

const INSTALLER_UP = 'SteamSetup.exe pid=3100'

const CASES: ProvisionCase[] = [
  // ---- the tracer: one setup of a bottle that did not exist, from the name check to the installer launch ----
  {
    id: ID('provision-fresh-bottle'),
    tag: 'none',
    steps: [
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        cxbottle: [{ seed: confFile('win64') }],
        downloads: [GOOD_DOWNLOAD],
        wineChecks: [{ ok: true }]
      }),
      // The installer's window: the raise loop's first attempt (1,500 ms) hits, the settle re-raise lands 2,500 ms later.
      advance(BOTTLED_TICK_MS, [INSTALLER_UP]),
      advance(2500, [INSTALLER_UP])
    ]
  },
  // ---- the refusals: nothing is spawned, nothing is written ----
  {
    id: ID('unsafe-name-refused'),
    tag: 'none',
    steps: [provision({}, { bottleName: 'a/../b' })]
  },
  {
    // The shared GOG/Epic bottle (`wineCrossoverBottle` of the global settings) is never provisioned into.
    id: ID('shared-wine-bottle-refused'),
    tag: 'none',
    options: {
      provision: { globalSettings: { wineCrossoverBottle: 'GameLib' } }
    },
    steps: [provision({}, { bottleName: 'GameLib' })]
  },
  {
    id: ID('non-crossover-engine-refused'),
    tag: 'none',
    steps: [
      provision(
        {},
        {
          wineVersion: {
            bin: '<HOME>/Games/Wine/bin/wine',
            name: 'Game Porting Toolkit',
            type: 'toolkit'
          }
        }
      )
    ]
  },
  {
    // CrossOver is not installed and the bottle does not exist: nothing is written and nothing is spawned.
    id: ID('crossover-missing'),
    tag: 'none',
    steps: [provision({ binDir: [null] })]
  },
  // ---- the arms that do not set a fresh bottle up ----
  {
    // A bottle with `cxbottle.conf` and `steam.exe` is ready: the row is written, the readiness reconcile flips
    // `provisioned`, and nothing is created, downloaded or run.
    id: ID('ready-bottle-short-circuits'),
    tag: 'bottled-setup-reuse',
    options: {
      provision: {
        files: { ...confFile('win64'), ...steamExeFile() },
        row: READY_ROW
      }
    },
    steps: [provision({ binDir: [BOTTLED_CROSSOVER_BIN_DIR] })]
  },
  {
    // `cxbottle.conf` without `steam.exe` resumes at the download: `cxbottle --create` is skipped.
    id: ID('half-provisioned-resumes'),
    tag: 'none',
    options: { provision: { files: confFile('win64'), row: READY_ROW } },
    steps: [
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        downloads: [GOOD_DOWNLOAD],
        wineChecks: [{ ok: true }]
      })
    ]
  },
  {
    // The create exits without leaving `cxbottle.conf`: the error, with the exit code and stderr only in the log.
    id: ID('create-leaves-no-conf'),
    tag: 'none',
    steps: [
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        cxbottle: [
          { code: 1, stderr: 'cxbottle: the template could not be read' }
        ]
      })
    ]
  },
  {
    id: ID('create-throws'),
    tag: 'none',
    steps: [
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        cxbottle: [{ rejects: 'spawn cxbottle ENOENT' }]
      })
    ]
  },
  {
    // The download fails part way: the `error` frame repeats the last running bytes and percent, the cut file stays at the
    // destination and nothing runs.
    id: ID('download-fails'),
    tag: 'none',
    steps: [
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        cxbottle: [{ seed: confFile('win64') }],
        downloads: [
          {
            progress: [[1048576, 524288, 40]],
            rejects: 'network down',
            partial: 'MZ cut'
          }
        ]
      })
    ]
  },
  {
    // The second setup of the same run finds the installer the first downloaded whole and does not download again.
    id: ID('payload-reused-by-a-second-setup'),
    tag: 'bottled-setup-reuse',
    steps: [
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        cxbottle: [{ seed: confFile('win64') }],
        downloads: [GOOD_DOWNLOAD],
        wineChecks: [{ ok: true }]
      }),
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        wineChecks: [{ ok: true }]
      })
    ]
  },
  {
    id: ID('installer-launch-fails'),
    tag: 'none',
    options: {
      provision: { files: confFile('win64'), row: READY_ROW },
      wineRejects: 'wine exploded'
    },
    steps: [
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        downloads: [GOOD_DOWNLOAD],
        wineChecks: [{ ok: true }]
      })
    ]
  },
  {
    // The installer is done when the command returns (a stand-in for the user finishing the click-through at once): the
    // Steam client is there, so `provisioned` is written `true`.
    id: ID('steam-exe-present-sets-provisioned'),
    tag: 'none',
    options: {
      provision: { files: confFile('win64'), row: READY_ROW },
      wineLeaves: steamExeFile()
    },
    steps: [
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        downloads: [GOOD_DOWNLOAD],
        wineChecks: [{ ok: true }]
      })
    ]
  },
  {
    // A wine given in the opts is stored in the row before anything else and is the CrossOver hint of the lookup.
    id: ID('wine-version-given-is-stored'),
    tag: 'none',
    steps: [
      provision(
        {
          binDir: [BOTTLED_CROSSOVER_BIN_DIR],
          cxbottle: [{ seed: confFile('win64') }],
          downloads: [GOOD_DOWNLOAD],
          wineChecks: [{ ok: true }]
        },
        { wineVersion: CX_WINE }
      )
    ]
  },
  {
    // The global wine is not CrossOver and the check corrects the settings to the CrossOver one: the corrected wine is
    // stored in the row.
    id: ID('wine-check-corrects-and-stores'),
    tag: 'none',
    options: {
      provision: {
        globalSettings: {
          wineVersion: {
            bin: '<HOME>/Games/Wine/bin/wine',
            name: 'Global Wine',
            type: 'wine'
          }
        }
      }
    },
    steps: [
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        cxbottle: [{ seed: confFile('win64') }],
        downloads: [GOOD_DOWNLOAD],
        wineChecks: [{ ok: true, correctTo: CX_WINE }]
      })
    ]
  },
  {
    // PD-03: the TypeScript recreates a stale win32 bottle as win10_64 (wineserver -k scoped to the bottle's prefix, the
    // reap of its survivors, `cxbottle --delete --force`, the fallback removal of the folder when the conf lingers, the
    // `provisioned: false` write, then a fresh create). The Rust port drops this recreate; recording it makes that an
    // explicit delta of the replay rather than a silent difference.
    id: ID('stale-win32-recreate'),
    tag: 'none',
    options: {
      provision: {
        files: { ...confFile('win32'), ...steamExe32File() },
        row: { ...READY_ROW, provisioned: true }
      }
    },
    steps: [
      provision({
        binDir: [BOTTLED_CROSSOVER_BIN_DIR],
        wineserver: [{}],
        reaps: [NO_REAP],
        // The delete leaves the conf in place (a delete that failed or was incomplete), so the folder is removed directly.
        cxbottle: [{}, { seed: confFile('win64') }],
        downloads: [GOOD_DOWNLOAD],
        wineChecks: [{ ok: true }]
      })
    ]
  }
]

const ALL_CASES = CASES
const CASE_IDS = ALL_CASES.map((c) => c.id)

/** A spawn, download, Wine check or Rust call the case did not script fails it, and so does an answer never consumed. */
function assertNoUnscripted(
  rig: BottledRig,
  def: ProvisionCase,
  op: string
): void {
  const violations = rig.takeViolations()
  if (violations.length > 0) {
    throw new Error(
      `${def.id}: ${op} made unscripted call(s): ${violations.join('; ')}`
    )
  }
  const pending = rig.pending()
  if (pending !== '') {
    throw new Error(
      `${def.id}: scripted answer(s) were never consumed after ${op}: ${pending}`
    )
  }
}

/** `<HOME>` spelled out in an object (a wine installation) for the profile. */
const spellHome = <T>(value: T, home: string): T =>
  JSON.parse(JSON.stringify(value).split('<HOME>').join(home)) as T

async function runCase(
  p: SteamBridgeOracleProfile,
  def: ProvisionCase
): Promise<{ seed: BottledRig['seed']; steps: GoldenStep[] }> {
  const rig = createBottledRig(p, { provision: {}, ...def.options })
  ;(downloadFile as jest.Mock).mockImplementation(rig.downloadFile)
  ;(checkWineBeforeLaunch as jest.Mock).mockImplementation(
    rig.checkWineBeforeLaunch
  )
  try {
    const steps: GoldenStep[] = []
    for (const stepDef of def.steps) {
      let input: Record<string, unknown> = {}
      let extra: Record<string, unknown> = {}
      if (stepDef.op === 'provision') {
        const opts =
          stepDef.opts !== undefined
            ? spellHome(stepDef.opts, p.home)
            : undefined
        input = { opts: stepDef.opts ?? null, answers: stepDef.answers ?? {} }
        rig.pushProvision(stepDef.answers ?? {})
        extra = {
          answer: await provisionBottle(
            rig.provisionDeps,
            opts as Parameters<typeof provisionBottle>[1]
          )
        }
        await rig.flush()
      } else {
        const ms = stepDef.ms ?? 0
        const times = stepDef.times ?? 1
        input = { ms, times, osascript: stepDef.osascript ?? [] }
        rig.pushOsascript(...(stepDef.osascript ?? []))
        for (let i = 0; i < times; i++) await rig.advance(ms)
      }
      assertNoUnscripted(rig, def, stepDef.op)
      steps.push(
        recordStep(p, stepDef.op, input, {
          ...extra,
          bottleStore: rig.bottleStore(),
          events: rig.takeEvents(),
          logs: rig.takeLogs()
        })
      )
    }
    return { seed: rig.seed, steps }
  } finally {
    rig.dispose()
  }
}

describe('steam bridge oracle: bottled_provision', () => {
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
    syncManifest(FAMILY, CASE_IDS, BOTTLED_PROVISION_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, BOTTLED_PROVISION_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, BOTTLED_PROVISION_FLOOR)
  })
})
