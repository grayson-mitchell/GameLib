/**
 * The bottled-Steam bottle facts oracle (Phase 96.3-05): the `bottled_facts` golden family, the vectors the TypeScript
 * pure-read twin and the Rust `bottled::facts` both meet (RESEARCH Pattern 3). It drives the real `getBottleSteamappsDir`
 * and the real `createSteamBottle(..)` readers `isSteamBottleProvisioned` and `getSteamBottleSettings` over a fake HOME
 * holding the bottle's files and the Steam bottle row.
 *
 * It records only what the TS twin keeps after the cutover. The functions the port deleted (`isBottleReady`,
 * `bottleWineArch`, `getBottleSteamExePath`) are not recorded here: the launch and provision families pin them. This
 * file stays and runs in compare mode as the twin's shared-vector test. It was re-recorded once in 96.3-18, when the
 * read-time store write `getSteamBottleSettings` made (Pitfall 2) went: the Steam bottle row is read-only to the twin, its
 * `set` throws, and every recorded step holds `storeWrites: []`.
 *
 * The CrossOver locator is scripted: `resolveCrossoverBinDir` answers a directory inside the fake HOME (and the case seeds
 * `<dir>/wine` or not) or `undefined`, and its calls (the hints) are recorded. The Steam bottle row is the real store inside
 * the profile, behind a guard that throws on any write (T-96.3-43). Nothing real is spawned (T-96.3-13).
 *
 * A step is one `read`, naming one of the three functions. It records the function, its input, its output (settings with
 * `<HOME>` standing for the profile root), the (always empty) Steam bottle row writes, the locator's calls and the row's keys
 * after the read. `GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1` records from the TypeScript; the default run recomputes and compares byte for
 * byte.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  goldenCase,
  recordStep,
  seedFiles,
  steamBridgeGoldenMode,
  syncManifest,
  withSteamBridgeOracleProfile,
  writeOrCompareGolden,
  type GateTag,
  type GoldenStep,
  type SteamBridgeOracleProfile
} from 'backend/testUtils/steamBridgeOracle/harness'
import {
  createSteamBottle,
  getBottleSteamappsDir
} from 'backend/storeManagers/steam/bottle'
import { DEFAULT_STEAM_BOTTLE_NAME } from 'backend/storeManagers/steam/constants'
import * as logger from 'backend/logger'

// The logger is spied, not module-mocked (backendDiCeilings jestMock ratchet): each case
// starts with silent log functions and an inert runner log writer.
beforeEach(() => {
  for (const name of [
    'logError',
    'logInfo',
    'logWarning',
    'logDebug'
  ] as const) {
    jest.spyOn(logger, name).mockImplementation(() => undefined)
  }
  jest
    .spyOn(logger, 'getRunnerLogWriter')
    .mockReturnValue({} as ReturnType<typeof logger.getRunnerLogWriter>)
})
afterEach(() => {
  jest.restoreAllMocks()
})

const FAMILY = 'bottled_facts'
const MODE = steamBridgeGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is the
 * floor.
 */
const BOTTLED_FACTS_FLOOR = 23

type ReadFn =
  | 'getBottleSteamappsDir'
  | 'isSteamBottleProvisioned'
  | 'getSteamBottleSettings'

interface StepDef {
  fn: ReadFn
  /** `getBottleSteamappsDir`: the bottle name it is asked for (default the case's bottle). */
  bottle?: string
}

interface FactsCase {
  id: string
  tag: GateTag
  /** Files under the bottle's folder (paths relative to it), each seeded as a placeholder. */
  bottleFiles?: string[]
  /** Other bottles' `cxbottle.conf` to seed, by name. */
  otherBottles?: string[]
  /** The Steam bottle row (the real store), `<HOME>` standing for the profile root. */
  row?: Record<string, unknown>
  /** The global settings `config.getSettings()` answers (default a non-CrossOver global Wine). */
  global?: Record<string, unknown>
  /** What the CrossOver locator answers: its bin directory (or none), and whether `<dir>/wine` exists. */
  crossover?: { binDir: boolean; wine: boolean }
  steps: StepDef[]
}

const ID = (name: string): string => `bottled_facts--${name}`

const dir = (
  fn: ReadFn = 'getBottleSteamappsDir',
  bottle?: string
): StepDef => ({
  fn,
  ...(bottle !== undefined ? { bottle } : {})
})
const read = (fn: ReadFn): StepDef => ({ fn })

const X86 = 'drive_c/Program Files (x86)/Steam'
const PF = 'drive_c/Program Files/Steam'
const CONF = 'cxbottle.conf'

const CROSSOVER_BIN =
  '<HOME>/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'

const GLOBAL_WINE = {
  bin: '<HOME>/Games/Wine/bin/wine',
  name: 'Global Wine',
  type: 'wine'
}
const GLOBAL_CROSSOVER = {
  bin: `${CROSSOVER_BIN}/wine`,
  name: 'CrossOver 24.0',
  type: 'crossover',
  wineserver: `${CROSSOVER_BIN}/wineserver`
}
const STORED_CROSSOVER = {
  bin: `${CROSSOVER_BIN}/wine`,
  name: 'CrossOver 25.0',
  type: 'crossover',
  wineserver: `${CROSSOVER_BIN}/wineserver`
}
const STORED_TOOLKIT = {
  bin: '<HOME>/Games/Toolkit/bin/wine',
  name: 'Game Porting Toolkit',
  type: 'toolkit'
}

const GLOBAL_SETTINGS = {
  wineVersion: GLOBAL_WINE,
  winePrefix: '<HOME>/Games/Prefixes/default',
  enableEsync: true,
  showFps: false
}

const LOCATABLE = { binDir: true, wine: true }

const CASES: FactsCase[] = [
  // ---- the steamapps dir, over both Program Files layouts ----
  {
    id: ID('steamapps-dir-x86-when-its-steam-exe-exists'),
    tag: 'none',
    bottleFiles: [CONF, `${X86}/steam.exe`],
    steps: [dir()]
  },
  {
    id: ID('steamapps-dir-program-files-when-only-its-steam-exe-exists'),
    tag: 'none',
    bottleFiles: [CONF, `${PF}/steam.exe`],
    steps: [dir()]
  },
  {
    id: ID('steamapps-dir-x86-wins-when-both-steam-exes-exist'),
    tag: 'none',
    bottleFiles: [CONF, `${X86}/steam.exe`, `${PF}/steam.exe`],
    steps: [dir()]
  },
  {
    // A `steam.exe` anywhere beats a directory alone: the plain `Program Files` exe wins over the x86 directory.
    id: ID('steamapps-dir-program-files-exe-beats-an-x86-directory'),
    tag: 'none',
    bottleFiles: [CONF, `${X86}/placeholder`, `${PF}/steam.exe`],
    steps: [dir()]
  },
  {
    id: ID('steamapps-dir-x86-when-only-both-directories-exist'),
    tag: 'none',
    bottleFiles: [CONF, `${X86}/placeholder`, `${PF}/placeholder`],
    steps: [dir()]
  },
  {
    id: ID('steamapps-dir-program-files-when-only-its-directory-exists'),
    tag: 'none',
    bottleFiles: [CONF, `${PF}/placeholder`],
    steps: [dir()]
  },
  {
    // Nothing of Steam in the bottle: the x86 path, so the pre-install download target is deterministic.
    id: ID('steamapps-dir-default-when-nothing-exists'),
    tag: 'none',
    bottleFiles: [CONF],
    steps: [dir()]
  },
  {
    id: ID('steamapps-dir-for-a-named-bottle'),
    tag: 'none',
    bottleFiles: [CONF],
    otherBottles: ['MySteam'],
    steps: [dir('getBottleSteamappsDir', 'MySteam')]
  },
  // ---- provisioned: cxbottle.conf under the stored (or default) bottle name ----
  {
    id: ID('provisioned-with-cxbottle-conf'),
    tag: 'none',
    bottleFiles: [CONF],
    steps: [read('isSteamBottleProvisioned')]
  },
  {
    id: ID('provisioned-without-cxbottle-conf'),
    tag: 'none',
    bottleFiles: [`${X86}/steam.exe`],
    steps: [read('isSteamBottleProvisioned')]
  },
  {
    id: ID('provisioned-follows-the-stored-bottle-name'),
    tag: 'none',
    bottleFiles: [],
    otherBottles: ['MySteam'],
    row: { bottleName: 'MySteam' },
    steps: [read('isSteamBottleProvisioned')]
  },
  {
    // The stored name has no `cxbottle.conf`: not provisioned, even though the default bottle has one.
    id: ID('provisioned-stored-name-without-its-conf-is-false'),
    tag: 'none',
    bottleFiles: [CONF],
    row: { bottleName: 'MySteam' },
    steps: [read('isSteamBottleProvisioned')]
  },
  // ---- the settings: the stored engine and the CrossOver correction, composed and never written ----
  {
    id: ID('settings-stored-crossover-engine-is-kept'),
    tag: 'none',
    row: { wineVersion: STORED_CROSSOVER },
    crossover: LOCATABLE,
    steps: [read('getSteamBottleSettings')]
  },
  {
    // A stored non-CrossOver engine and a locatable CrossOver: the CrossOver engine is used for the read and the row is left
    // as it was (Pitfall 2: the read-time write is gone). The locator is asked with the stored engine's bin as its hint.
    id: ID('settings-stored-non-crossover-engine-is-corrected-without-a-write'),
    tag: 'none',
    row: { wineVersion: STORED_TOOLKIT },
    crossover: LOCATABLE,
    steps: [read('getSteamBottleSettings')]
  },
  {
    // Nothing stores the correction, so the second read finds the row as the first did and asks the locator again.
    id: ID('settings-second-read-corrects-again-and-writes-nothing'),
    tag: 'none',
    row: { wineVersion: STORED_TOOLKIT },
    crossover: LOCATABLE,
    steps: [read('getSteamBottleSettings'), read('getSteamBottleSettings')]
  },
  {
    // No stored engine and a CrossOver global one: it is the candidate and still a CrossOver engine, and nothing is written.
    id: ID(
      'settings-no-stored-engine-global-crossover-is-kept-without-a-write'
    ),
    tag: 'none',
    global: { ...GLOBAL_SETTINGS, wineVersion: GLOBAL_CROSSOVER },
    crossover: LOCATABLE,
    steps: [read('getSteamBottleSettings')]
  },
  {
    id: ID(
      'settings-no-stored-engine-global-wine-is-corrected-without-a-write'
    ),
    tag: 'none',
    crossover: LOCATABLE,
    steps: [read('getSteamBottleSettings')]
  },
  {
    // Nothing locatable (dev, CI, non-macOS): the candidate stays and nothing is written.
    id: ID('settings-nothing-locatable-keeps-the-candidate'),
    tag: 'none',
    row: { wineVersion: STORED_TOOLKIT },
    steps: [read('getSteamBottleSettings')]
  },
  {
    // The locator answers a directory but CrossOver's `wine` is not in it: the same as nothing locatable.
    id: ID('settings-located-dir-without-a-wine-binary-keeps-the-candidate'),
    tag: 'none',
    row: { wineVersion: STORED_TOOLKIT },
    crossover: { binDir: true, wine: false },
    steps: [read('getSteamBottleSettings')]
  },
  {
    id: ID('settings-stored-wine-crossover-bottle-name-is-used'),
    tag: 'none',
    row: { wineVersion: STORED_CROSSOVER, wineCrossoverBottle: 'MySteam' },
    crossover: LOCATABLE,
    steps: [read('getSteamBottleSettings')]
  },
  {
    id: ID('settings-default-bottle-name-when-none-is-stored'),
    tag: 'none',
    row: { wineVersion: STORED_CROSSOVER },
    crossover: LOCATABLE,
    steps: [read('getSteamBottleSettings')]
  },
  {
    // The settings read the row's `wineCrossoverBottle`, never its `bottleName`: a stored `bottleName` alone leaves the
    // composed settings on the default bottle (a quirk the port reproduces or fixes on purpose).
    id: ID('settings-bottle-name-key-is-not-the-wine-crossover-bottle-key'),
    tag: 'none',
    row: { wineVersion: STORED_CROSSOVER, bottleName: 'MySteam' },
    crossover: LOCATABLE,
    steps: [read('getSteamBottleSettings')]
  },
  {
    // Global settings with no engine at all and nothing locatable: the read does not throw and carries no engine.
    id: ID('settings-global-has-no-wine-version-and-nothing-locatable'),
    tag: 'none',
    global: { winePrefix: '<HOME>/Games/Prefixes/default' },
    steps: [read('getSteamBottleSettings')]
  }
]

const ALL_CASES = CASES
const CASE_IDS = ALL_CASES.map((c) => c.id)

const spell = (value: unknown, home: string): unknown =>
  JSON.parse(JSON.stringify(value).split('<HOME>').join(home)) as unknown

/** A plain, JSON-safe copy of a value. */
const plain = (value: unknown): unknown =>
  value === undefined ? null : (JSON.parse(JSON.stringify(value)) as unknown)

const BOTTLES_ROOT = 'Library/Application Support/CrossOver/Bottles'

function runCase(
  p: SteamBridgeOracleProfile,
  def: FactsCase
): {
  seed: {
    config: unknown
    stores: Record<string, unknown>
    files: Record<string, string>
  }
  steps: GoldenStep[]
} {
  const home = p.home
  const row = def.row ?? {}
  const storedName =
    typeof row.bottleName === 'string' ? row.bottleName : undefined
  const bottleName = storedName ?? DEFAULT_STEAM_BOTTLE_NAME

  // ---- the seed: the bottle's files, the CrossOver wine, the row ----
  const seededFiles: Record<string, string> = {}
  for (const rel of def.bottleFiles ?? []) {
    seededFiles[`${BOTTLES_ROOT}/${DEFAULT_STEAM_BOTTLE_NAME}/${rel}`] =
      rel === CONF ? '[Bottle]\n"WineArch" = "win64"\n' : 'placeholder'
  }
  for (const other of def.otherBottles ?? []) {
    seededFiles[`${BOTTLES_ROOT}/${other}/${CONF}`] =
      '[Bottle]\n"WineArch" = "win64"\n'
  }
  const crossover = def.crossover
  if (crossover?.binDir && crossover.wine) {
    seededFiles[CROSSOVER_BIN.replace('<HOME>/', '') + '/wine'] =
      'crossover wine'
  }
  const files = seedFiles(p, seededFiles)
  const realStore = p.stores.steam.steamBottleConfigStore as unknown as {
    set(key: string, value: unknown): void
    get_nodefault(key: string): unknown
  }
  for (const [key, value] of Object.entries(row)) {
    realStore.set(key, spell(value, home))
  }
  // The row's own file is part of the seed: baseline again so a step's `files.created` shows only what a read wrote.
  seedFiles(p, {})

  // ---- the guard and the recorder: a read may not write the store (T-96.3-43), and the locator's calls ----
  const store = {
    get_nodefault: (key: string): unknown => realStore.get_nodefault(key),
    set: (key: string): void => {
      throw new Error(`a read wrote the Steam bottle row (${key})`)
    }
  }
  const calls: Array<{ hintWineBins: string[] | null }> = []
  const answer = (): string | undefined =>
    crossover?.binDir ? (spell(CROSSOVER_BIN, home) as string) : undefined
  const settings = spell(def.global ?? GLOBAL_SETTINGS, home)
  const paths = { userHome: home }
  const bottle = createSteamBottle({
    crossover: {
      resolveCrossoverBinDir: (opts) => {
        calls.push({ hintWineBins: opts?.hintWineBins ?? null })
        return answer()
      }
    },
    stores: { steam: { steamBottleConfigStore: store as never } },
    config: { getSettings: () => settings } as never,
    paths
  })

  const steps: GoldenStep[] = []
  for (const stepDef of def.steps) {
    let output: unknown
    let input: Record<string, unknown> = { fn: stepDef.fn }
    if (stepDef.fn === 'getBottleSteamappsDir') {
      const name = stepDef.bottle ?? bottleName
      input = { fn: stepDef.fn, bottleName: name }
      output = getBottleSteamappsDir(paths, name)
    } else if (stepDef.fn === 'isSteamBottleProvisioned') {
      output = bottle.isSteamBottleProvisioned()
    } else {
      const got = bottle.getSteamBottleSettings() as unknown as Record<
        string,
        unknown
      >
      output = { settings: got, keys: Object.keys(got).sort() }
    }
    steps.push(
      recordStep(p, 'read', input, {
        output,
        storeWrites: [],
        crossoverCalls: calls.splice(0),
        row: {
          bottleName: realStore.get_nodefault('bottleName') ?? null,
          wineCrossoverBottle:
            realStore.get_nodefault('wineCrossoverBottle') ?? null,
          wineVersion: realStore.get_nodefault('wineVersion') ?? null,
          provisioned: realStore.get_nodefault('provisioned') ?? null
        }
      })
    )
  }
  return {
    seed: {
      config: plain(settings),
      stores: {
        steam_bottle_config: row,
        scripted_crossover_locator: {
          binDir: crossover?.binDir ? CROSSOVER_BIN : null,
          wineBinaryExists: crossover?.wine ?? false
        }
      },
      files
    },
    steps
  }
}

describe('steam bridge oracle: bottled_facts', () => {
  it.each(ALL_CASES.map((c) => [c.id, c] as const))('%s', async (_id, def) => {
    await withSteamBridgeOracleProfile((p) => {
      const { seed, steps } = runCase(p, def)
      const recorded = JSON.stringify(steps)
      // The goldens carry the profile root as `<HOME>` and nothing of the machine that recorded them (T-96.3-12).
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
    syncManifest(FAMILY, CASE_IDS, BOTTLED_FACTS_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, BOTTLED_FACTS_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, BOTTLED_FACTS_FLOOR)
  })
})
