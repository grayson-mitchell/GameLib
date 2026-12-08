/**
 * The wine-flags and umu oracle (91.1-06, D-13): what `getWineFlags`, `getWineFlagsArray`, `getUmuPath` and
 * `isUmuSupported` answer for every wine type, recorded from the TypeScript before 91.1-08 ports
 * `get_wine_flags` into `gamelib-launch` (shared with 92's GOG and Amazon launches).
 *
 * Every case is a golden `wine_flags/<case>.json` under the gamelib-launch fixtures. No expected value is typed
 * by hand: `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes the goldens from the TypeScript and the default run
 * compares, so a hand edit of a golden fails.
 *
 * Each case runs on a fresh `withLegendaryOracleProfile` (two-profile rule, the isolated arm), on an injected
 * platform, with `PATH` set to one profile-local directory that does or does not hold an executable `umu-run`
 * (saved before the case and restored in `finally`, T-91.1-10). Whether the runtime's default umu copy
 * (`paths.defaultUmuPath`) exists is set per case. A recorded answer that looks wrong is kept as recorded (D-15).
 *
 * Case ids are `wine-flags--<platform>--<what>`.
 */
import { chmodSync, mkdirSync, realpathSync, writeFileSync } from 'fs'
import { dirname, join } from 'path'
import {
  getUmuPath,
  getWineFlags,
  getWineFlagsArray,
  isUmuSupported
} from 'backend/utils/compatibility_layers'
import {
  injectPlatform,
  withInjected
} from 'backend/testUtils/launchOracle/probes'
import type { OraclePlatform } from 'backend/testUtils/engineWineOracle/harness'
import {
  assertManifest,
  expectEmptyCasesToFail,
  syncManifest,
  withLegendaryOracleProfile,
  writeOrCompareGolden
} from 'backend/testUtils/legendaryOracle/harness'
import type { GameSettings, WineInstallation } from 'common/types'

const SLICE = 'wine_flags'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 28

/** The fixtures root of the gamelib-launch crate: the harness defaults to the legendary crate's. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')
const GOLDEN_OPTIONS = {
  root: join(
    REPO_ROOT,
    'src-tauri',
    'crates',
    'gamelib-launch',
    'tests',
    'fixtures'
  )
}

type WineType = WineInstallation['type']

interface FlagsCase {
  id: string
  platform: OraclePlatform
  /** The wine installation's type; an unknown one is passed through as a string. */
  wineType: string
  /** The installation's `bin`, as stored (a quoted one is an old config). */
  wineBin: string
  /** The wrapper handed to `getWineFlags`; `''` is none. */
  wrapper: string
  disableUMU?: boolean
  /** An executable `umu-run` in the one directory `PATH` holds. */
  umuOnPath?: boolean
  /** The runtime's own copy at `paths.defaultUmuPath` exists. */
  defaultUmuExists?: boolean
}

const WINE_BIN = '/opt/oracle/wine/bin/wine'
const PROTON_BIN = '/opt/oracle/proton/proton'
const TOOLKIT_BIN = '/opt/oracle/toolkit/bin/wine64'
const CROSSOVER_BIN = '/opt/oracle/crossover/bin/wine'
const WRAPPER = 'gamemoderun'

const CASES: FlagsCase[] = [
  // --- linux: proton, with and without umu ---------------------------------------------------
  {
    id: 'wine-flags--linux--proton-umu-on-path',
    platform: 'linux',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: '',
    umuOnPath: true
  },
  {
    id: 'wine-flags--linux--proton-umu-on-path-with-wrapper',
    platform: 'linux',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: WRAPPER,
    umuOnPath: true
  },
  {
    id: 'wine-flags--linux--proton-umu-default-runtime',
    platform: 'linux',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: '',
    defaultUmuExists: true
  },
  {
    id: 'wine-flags--linux--proton-umu-default-runtime-with-wrapper',
    platform: 'linux',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: WRAPPER,
    defaultUmuExists: true
  },
  {
    id: 'wine-flags--linux--proton-umu-on-path-wins-over-default',
    platform: 'linux',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: '',
    umuOnPath: true,
    defaultUmuExists: true
  },
  {
    id: 'wine-flags--linux--proton-umu-missing',
    platform: 'linux',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: ''
  },
  {
    id: 'wine-flags--linux--proton-umu-missing-with-wrapper',
    platform: 'linux',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: WRAPPER
  },
  {
    id: 'wine-flags--linux--proton-disable-umu',
    platform: 'linux',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: '',
    disableUMU: true,
    umuOnPath: true
  },
  {
    id: 'wine-flags--linux--proton-disable-umu-with-wrapper',
    platform: 'linux',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: WRAPPER,
    disableUMU: true,
    defaultUmuExists: true
  },
  {
    id: 'wine-flags--linux--proton-disable-umu-false-is-supported',
    platform: 'linux',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: '',
    disableUMU: false,
    umuOnPath: true
  },
  // --- linux: the other wine types -----------------------------------------------------------
  {
    id: 'wine-flags--linux--wine-no-wrapper',
    platform: 'linux',
    wineType: 'wine',
    wineBin: WINE_BIN,
    wrapper: ''
  },
  {
    id: 'wine-flags--linux--wine-with-wrapper',
    platform: 'linux',
    wineType: 'wine',
    wineBin: WINE_BIN,
    wrapper: WRAPPER
  },
  {
    id: 'wine-flags--linux--wine-quoted-bin',
    platform: 'linux',
    wineType: 'wine',
    wineBin: `'${WINE_BIN}'`,
    wrapper: ''
  },
  {
    id: 'wine-flags--linux--proton-quoted-bin-umu-missing',
    platform: 'linux',
    wineType: 'proton',
    wineBin: `'${PROTON_BIN}'`,
    wrapper: WRAPPER
  },
  {
    id: 'wine-flags--linux--toolkit-no-wrapper',
    platform: 'linux',
    wineType: 'toolkit',
    wineBin: TOOLKIT_BIN,
    wrapper: ''
  },
  {
    id: 'wine-flags--linux--crossover-with-wrapper',
    platform: 'linux',
    wineType: 'crossover',
    wineBin: CROSSOVER_BIN,
    wrapper: WRAPPER
  },
  {
    id: 'wine-flags--linux--unknown-type',
    platform: 'linux',
    wineType: 'oracle-unknown',
    wineBin: WINE_BIN,
    wrapper: WRAPPER,
    umuOnPath: true
  },
  // --- mac -----------------------------------------------------------------------------------
  {
    id: 'wine-flags--mac--wine-no-wrapper',
    platform: 'mac',
    wineType: 'wine',
    wineBin: WINE_BIN,
    wrapper: ''
  },
  {
    id: 'wine-flags--mac--wine-with-wrapper',
    platform: 'mac',
    wineType: 'wine',
    wineBin: WINE_BIN,
    wrapper: WRAPPER
  },
  {
    id: 'wine-flags--mac--toolkit-with-wrapper',
    platform: 'mac',
    wineType: 'toolkit',
    wineBin: TOOLKIT_BIN,
    wrapper: WRAPPER
  },
  {
    id: 'wine-flags--mac--crossover-no-wrapper',
    platform: 'mac',
    wineType: 'crossover',
    wineBin: CROSSOVER_BIN,
    wrapper: ''
  },
  {
    id: 'wine-flags--mac--crossover-with-wrapper',
    platform: 'mac',
    wineType: 'crossover',
    wineBin: CROSSOVER_BIN,
    wrapper: WRAPPER
  },
  {
    id: 'wine-flags--mac--proton-is-not-umu-supported',
    platform: 'mac',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: WRAPPER,
    umuOnPath: true,
    defaultUmuExists: true
  },
  {
    id: 'wine-flags--mac--unknown-type',
    platform: 'mac',
    wineType: 'oracle-unknown',
    wineBin: WINE_BIN,
    wrapper: ''
  },
  // --- windows -------------------------------------------------------------------------------
  {
    id: 'wine-flags--windows--wine-with-wrapper',
    platform: 'windows',
    wineType: 'wine',
    wineBin: WINE_BIN,
    wrapper: WRAPPER
  },
  {
    id: 'wine-flags--windows--proton-is-not-umu-supported',
    platform: 'windows',
    wineType: 'proton',
    wineBin: PROTON_BIN,
    wrapper: '',
    defaultUmuExists: true
  },
  {
    id: 'wine-flags--windows--crossover-no-wrapper',
    platform: 'windows',
    wineType: 'crossover',
    wineBin: CROSSOVER_BIN,
    wrapper: ''
  },
  {
    id: 'wine-flags--windows--unknown-type',
    platform: 'windows',
    wineType: 'oracle-unknown',
    wineBin: WINE_BIN,
    wrapper: ''
  }
]

/** `text` with the profile-local `PATH` directory (both spellings of it) replaced by `<UMU_BIN>`. */
function replaceBinDir(text: string, binDir: string): string {
  let out = text
  const spellings = new Set([binDir, realpathSync(binDir)])
  for (const spelling of [...spellings].sort((a, b) => b.length - a.length)) {
    out = out.split(spelling).join('<UMU_BIN>')
  }
  return out
}

function mapStrings<T>(value: T, fn: (text: string) => string): T {
  if (typeof value === 'string') return fn(value) as T
  if (Array.isArray(value)) {
    return value.map((entry: unknown) => mapStrings(entry, fn)) as T
  }
  if (value !== null && typeof value === 'object') {
    return Object.fromEntries(
      Object.entries(value as Record<string, unknown>).map(([k, v]) => [
        k,
        mapStrings(v, fn)
      ])
    ) as T
  }
  return value
}

async function runCase(c: FlagsCase): Promise<Record<string, unknown>> {
  return withLegendaryOracleProfile(async (profile) => {
    const { paths } = profile
    const binDir = join(profile.home, 'umu-bin')
    mkdirSync(binDir, { recursive: true })
    if (c.umuOnPath) {
      const umuRun = join(binDir, 'umu-run')
      writeFileSync(umuRun, '#!/bin/sh\n')
      chmodSync(umuRun, 0o755)
    }
    if (c.defaultUmuExists) {
      mkdirSync(dirname(paths.defaultUmuPath), { recursive: true })
      writeFileSync(paths.defaultUmuPath, '#!/bin/sh\n')
    }
    const settings = {
      wineVersion: {
        bin: c.wineBin,
        name: `oracle ${c.wineType}`,
        type: c.wineType as WineType
      },
      ...(c.disableUMU === undefined ? {} : { disableUMU: c.disableUMU })
    } as unknown as GameSettings
    const deps = { paths: { defaultUmuPath: paths.defaultUmuPath } }

    const savedPath = process.env.PATH
    const restorePath = () => {
      if (savedPath === undefined) delete process.env.PATH
      else process.env.PATH = savedPath
    }
    const restores = [injectPlatform(c.platform), restorePath]
    return withInjected(restores, async () => {
      process.env.PATH = binDir
      const record = {
        case: c.id,
        platform: c.platform,
        input: {
          wineVersion: settings.wineVersion,
          disableUMU: c.disableUMU ?? null,
          wrapper: c.wrapper,
          umuOnPath: c.umuOnPath ?? false,
          defaultUmuExists: c.defaultUmuExists ?? false
        },
        flags: await getWineFlags(deps, settings, c.wrapper),
        flagsArray: await getWineFlagsArray(deps, settings, c.wrapper),
        umuPath: await getUmuPath(deps),
        umuSupported: await isUmuSupported(deps, settings),
        umuSupportedNoCheck: await isUmuSupported(deps, settings, false)
      }
      return profile.normaliseValue(
        mapStrings(record, (text) => replaceBinDir(text, binDir))
      )
    })
  })
}

describe('wine flags and umu oracle (91.1-06)', () => {
  it.each(CASES.map((c) => [c.id, c] as const))('%s', async (_id, c) => {
    const record = await runCase(c)
    writeOrCompareGolden(SLICE, c.id, record, GOLDEN_OPTIONS)
  })

  it('has the vacuous-pass guards', () => {
    const ids = CASES.map((c) => c.id)
    syncManifest(SLICE, ids, CASE_FLOOR, {}, GOLDEN_OPTIONS)
    assertManifest(SLICE, ids, CASE_FLOOR, GOLDEN_OPTIONS)
  })

  it('an empty case list fails the floor', () => {
    expectEmptyCasesToFail(SLICE, CASE_FLOOR)
  })
})
