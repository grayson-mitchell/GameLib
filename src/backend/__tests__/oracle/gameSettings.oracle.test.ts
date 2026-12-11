/**
 * The per-game settings merge oracle (91.1-03, D-13, D-24): what `GameConfig.get(app).getSettings()`,
 * `GlobalConfig.getSettings()` and `getFactoryDefaults()` answer, recorded from the TypeScript before
 * the Rust launch hook (91.1-07) and the Linux EOS prefix lookup (91.1-22) port the merge.
 *
 * Every case is a golden `game_settings/<case>.json` under the gamelib-engine fixtures. No expected value
 * is typed by hand: `GAMELIB_WRITE_LEGENDARY_GOLDEN=1` writes the goldens from the TypeScript and the
 * default run compares, so a hand edit of a golden fails.
 *
 * Each case runs on a fresh `withLegendaryOracleProfile` (two-profile rule, the isolated arm:
 * `createFakeHomeProfile()` underneath), on an injected platform. The default Wine installation the
 * factory defaults read (`getDefaultWineBinary`, which probes the host `PATH`) is injected too and recorded
 * as `defaultWine`, so a Rust replay can feed the same one to its `default_wine` hook.
 *
 * A case's documents are seeded through a store root the TypeScript itself uses (`writeSettingsDoc`), never
 * with a `writeFileSync` behind the store's back. The case then runs one of two steps:
 *   - `fresh-from-file`: a new root, `GlobalConfig` and `GameConfig` over the seeded files;
 *   - `after-set-setting`: the same, then `GlobalConfig.setSetting`, and both answers read again from the
 *     same instance. The TypeScript serves `GlobalConfig.getSettings()` from an in-memory cache once it has
 *     one, so this golden shows what the cache holds against `stored` (what the flush put in the file):
 *     the Rust port reads the store cell and must match the flushed state, not the cache.
 *
 * Case ids are `game-settings--<platform>--<what>`; the `set-global` pair adds `--<step>`. A recorded answer
 * that looks wrong is kept as recorded (D-15): the SUMMARY lists those for 91.1-07.
 */
import { join } from 'path'
import * as compatibilityLayers from 'backend/utils/compatibility_layers'
import * as environment from 'backend/constants/environment'
import { createGlobalConfig } from 'backend/config'
import { createGameConfigs } from 'backend/game_config'
import {
  currentGameConfigVersion,
  currentGlobalConfigVersion
} from 'backend/constants/others'
import { readSettingsDoc, writeSettingsDoc } from 'backend/stores/settingsDocs'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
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
import type { WineInstallation } from 'common/types'

const SLICE = 'game_settings'
/** The count of cases this file records; lowering the committed MANIFEST alone cannot weaken the guard. */
const CASE_FLOOR = 28

/** The fixtures root of the gamelib-engine crate: the harness defaults to the legendary crate's. */
const REPO_ROOT = join(__dirname, '..', '..', '..', '..')
const GOLDEN_OPTIONS = {
  root: join(
    REPO_ROOT,
    'src-tauri',
    'crates',
    'gamelib-engine',
    'tests',
    'fixtures'
  )
}

const APP = 'oracle-app'

type Json = Record<string, unknown>
type Step = 'fresh-from-file' | 'after-set-setting'

/** A fixed Wine installation for the factory default; no host path, so no placeholder is needed. */
const WINE: WineInstallation = {
  bin: '/opt/oracle/wine/bin/wine',
  name: 'wine',
  type: 'wine',
  wineserver: '/opt/oracle/wine/bin/wineserver'
}

interface SettingsCase {
  id: string
  platform: OraclePlatform
  /** The installation `getDefaultWineBinary` answers; windows never asks, so it is `null` there. */
  defaultWine: WineInstallation | null
  /** `FLATPAK_ID` set: `isFlatpak` true. */
  flatpak?: boolean
  /** The `defaultSettings` of a stored `config.json`; absent: no global document. */
  globalDoc?: Json
  /** The game's own settings under `<app>` in `GamesConfig/<app>.json`; absent: no game document. */
  gameDoc?: Json
  step: Step
  /**
   * The key and value handed to `GlobalConfig.setSetting` before the answers are read: on the same
   * instance (`after-set-setting`) or over a new one built on the flushed file (`fresh-from-file`).
   */
  setSetting?: { key: string; value: unknown }
}

const TOOLKIT: WineInstallation = {
  bin: '/opt/oracle/toolkit/bin/wine64',
  name: 'Game Porting Toolkit',
  type: 'toolkit'
}

const PROTON: WineInstallation = {
  bin: '/opt/oracle/proton/proton',
  name: 'Proton 9',
  type: 'proton'
}

const PLATFORMS: readonly OraclePlatform[] = ['mac', 'linux', 'windows']

/** The platform's default Wine: windows never asks for one. */
const wineOf = (platform: OraclePlatform): WineInstallation | null =>
  platform === 'windows' ? null : WINE

/** The cases every platform runs; `what` names the behaviour in config.ts / game_config.ts they pin. */
function commonCases(platform: OraclePlatform): SettingsCase[] {
  const base = { platform, defaultWine: wineOf(platform) }
  const id = (what: string) => `game-settings--${platform}--${what}`
  return [
    // No global and no game document: the global defaults, `disableUMU: false` (a new game).
    { ...base, id: id('no-documents'), step: 'fresh-from-file' },
    // Stored global keys merge over the factory defaults; a key the factory does not know is kept.
    {
      ...base,
      id: id('stored-global-keys'),
      globalDoc: {
        language: 'fr',
        enableEsync: false,
        maxWorkers: 4,
        showFps: true,
        useGameMode: true,
        launcherArgs: '-windowed',
        customWinePaths: ['/opt/oracle/custom-wine'],
        enviromentOptions: [{ key: 'DXVK_HUD', value: 'fps' }],
        unknownOracleKey: 'kept'
      },
      step: 'fresh-from-file'
    },
    // The legacy `defaultWinePrefix` alone: back-filled into `defaultWinePrefixDir`.
    {
      ...base,
      id: id('legacy-default-wine-prefix'),
      globalDoc: { defaultWinePrefix: '/opt/oracle/legacy-prefix' },
      step: 'fresh-from-file'
    },
    // A global `winePrefix` that starts with `~`: expanded, and '' on windows.
    {
      ...base,
      id: id('global-wine-prefix-tilde'),
      globalDoc: { winePrefix: '~/Games/Prefixes/global' },
      step: 'fresh-from-file'
    },
    // A game document that exists but holds no settings: no `disableUMU` default.
    {
      ...base,
      id: id('game-doc-present-empty'),
      globalDoc: {},
      gameDoc: {},
      step: 'fresh-from-file'
    },
    // A game document overriding wine, prefix (with `~`), language, environment and target exe.
    {
      ...base,
      id: id('game-overrides'),
      globalDoc: { winePrefix: '/opt/oracle/global-prefix' },
      gameDoc: {
        wineVersion: PROTON,
        winePrefix: '~/Games/Prefixes/game',
        language: 'de',
        enviromentOptions: [{ key: 'MANGOHUD', value: '1' }],
        targetExe: 'Game.exe'
      },
      step: 'fresh-from-file'
    },
    // `setSetting` on the global config, read on the same instance (the TS in-memory cache) ...
    {
      ...base,
      id: id('set-global--after-set-setting'),
      globalDoc: { language: 'fr' },
      setSetting: { key: 'winePrefix', value: '~/Games/Prefixes/set' },
      step: 'after-set-setting'
    },
    // ... and read again over a new instance built on the flushed file.
    {
      ...base,
      id: id('set-global--fresh-from-file'),
      globalDoc: { language: 'fr' },
      setSetting: { key: 'winePrefix', value: '~/Games/Prefixes/set' },
      step: 'fresh-from-file'
    }
  ]
}

const CASES: SettingsCase[] = [
  ...PLATFORMS.flatMap(commonCases),
  // mac only: `wineCrossoverBottle` is carried from the global document.
  {
    id: 'game-settings--mac--crossover-bottle',
    platform: 'mac',
    defaultWine: WINE,
    globalDoc: { wineCrossoverBottle: 'OracleBottle' },
    step: 'fresh-from-file'
  },
  // A `toolkit` default wine: `advertiseAvxForRosetta` is true on mac only.
  {
    id: 'game-settings--mac--toolkit-default-wine',
    platform: 'mac',
    defaultWine: TOOLKIT,
    step: 'fresh-from-file'
  },
  {
    id: 'game-settings--linux--toolkit-default-wine',
    platform: 'linux',
    defaultWine: TOOLKIT,
    step: 'fresh-from-file'
  },
  // linux under Flatpak: `checkForUpdatesOnStartup` and `useGameMode` follow `isFlatpak`.
  {
    id: 'game-settings--linux--flatpak',
    platform: 'linux',
    defaultWine: WINE,
    flatpak: true,
    step: 'fresh-from-file'
  }
]

/** Both env keys the default Steam root reads are cleared, so a host value cannot reach a golden. */
const ENV_KEYS = ['GAMELIB_STEAM_ROOT_DEFAULT', 'PROGRAMFILES(X86)'] as const

function clearHostEnv(): () => void {
  const saved = ENV_KEYS.map((key) => [key, process.env[key]] as const)
  for (const key of ENV_KEYS) delete process.env[key]
  return () => {
    for (const [key, value] of saved) {
      if (value === undefined) delete process.env[key]
      else process.env[key] = value
    }
  }
}

/** The `configStore` dep of `setSetting`: only its two members are called, and neither is recorded. */
const noopConfigStore = {
  get_nodefault: () => undefined,
  set: () => undefined
}

/** One whole `config.json` / `GamesConfig/<app>.json` document read back from the profile's disk. */
function readStored(path: string): unknown {
  return readSettingsDoc({}, path) ?? null
}

async function runCase(c: SettingsCase): Promise<Json> {
  return withLegendaryOracleProfile(async (profile) => {
    const { paths } = profile
    const restores = [
      injectPlatform(c.platform),
      clearHostEnv(),
      (() => {
        const spy = jest
          .spyOn(compatibilityLayers, 'getDefaultWineBinary')
          .mockImplementation(() => {
            if (!c.defaultWine) {
              throw new Error(`${c.id}: the default wine was asked for`)
            }
            return c.defaultWine
          })
        return () => spy.mockRestore()
      })(),
      (() => {
        if (!c.flatpak) return () => undefined
        const replaced = jest.replaceProperty(environment, 'isFlatpak', true)
        return () => replaced.restore()
      })()
    ]
    return withInjected(restores, async () => {
      // Seed through a root the TypeScript uses; the case itself then runs over a new root.
      const seedRoot = createTestStoreRoot(paths.appFolder)
      if (c.globalDoc !== undefined) {
        writeSettingsDoc(seedRoot, paths.configPath, {
          defaultSettings: c.globalDoc,
          version: currentGlobalConfigVersion
        })
      }
      if (c.gameDoc !== undefined) {
        writeSettingsDoc(seedRoot, join(paths.gamesConfigPath, `${APP}.json`), {
          [APP]: c.gameDoc,
          version: currentGameConfigVersion,
          explicit: true
        })
      }
      const build = () => {
        const root = createTestStoreRoot(paths.appFolder)
        return {
          root,
          globalConfig: createGlobalConfig({
            requestRustInvoke: jest.fn(),
            root,
            paths
          })
        }
      }
      let { root, globalConfig } = build()
      if (c.setSetting) {
        globalConfig.setSetting(c.setSetting.key as never, c.setSetting.value, {
          configStore: noopConfigStore as never
        })
        // A new instance over a new root: only what the flush put in the file survives.
        if (c.step === 'fresh-from-file') ({ root, globalConfig } = build())
      } else if (c.step === 'after-set-setting') {
        throw new Error(`${c.id}: after-set-setting needs a setSetting`)
      }
      const gameConfigs = createGameConfigs({
        config: globalConfig,
        root,
        paths
      })
      const gameSettings = await gameConfigs.get(APP).getSettings()
      const record: Json = {
        case: c.id,
        platform: c.platform,
        defaultWine: c.defaultWine,
        flatpak: c.flatpak ?? false,
        seed: {
          globalDoc: c.globalDoc ?? null,
          gameDoc: c.gameDoc ?? null,
          setSetting: c.setSetting ?? null
        },
        step: c.step,
        factoryDefaults: globalConfig.getFactoryDefaults(),
        globalSettings: globalConfig.getSettings(),
        gameSettings,
        stored: {
          globalDoc: readStored(paths.configPath),
          gameDoc: readStored(join(paths.gamesConfigPath, `${APP}.json`))
        }
      }
      return profile.normaliseValue(record)
    })
  })
}

describe('game settings merge oracle (91.1-03)', () => {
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
