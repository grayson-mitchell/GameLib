/**
 * Unit tests for the pure-read Steam bottle twin (96.3-18) — path resolution, the
 * provisioned-state signal, the T-17-01 sanitizer chokepoint, and the GameSettings
 * composition helper. The twin only reads: no test here lets a read reach the store's `set`
 * (Pitfall 2, T-96.3-43). The shared `bottled_facts` vectors are in
 * `__tests__/oracle/steamBridgeBottledFacts.oracle.test.ts`.
 *
 * Mock strategy follows steam/__tests__/games.test.ts:
 *  - resetMocks: true in jest.config means mock implementations must be
 *    re-established in each test
 *  - graceful-fs mocked (existsSync) — no real filesystem access
 */
import { existsSync } from 'graceful-fs'
import { createContainedHomeAppPaths } from 'backend/testUtils/testAppPaths'
import {
  createSteamBottle,
  getBottleSteamappsDir,
  DEFAULT_BRIDGE_BOTTLE_NAME
} from '../bottle'
import {
  getBottleDir,
  isBottleProvisioned,
  sanitizeBottleName
} from 'backend/enginewine/twin'
import { createTestStores } from 'backend/testUtils/testServices'
import { DEFAULT_STEAM_BOTTLE_NAME } from '../constants'
import type { WineInstallation, GameSettings } from 'common/types'
import type { Stores } from 'backend/services/types'

const { steamBottleConfigStore } =
  jest.requireMock<Stores['steam']>('../stores')

jest.mock('graceful-fs', () => ({
  existsSync: jest.fn()
}))

jest.mock('../stores', () => ({
  steamBottleConfigStore: {
    get: jest.fn(),
    get_nodefault: jest.fn(),
    set: jest.fn()
  }
}))

// isSnap is provided because backend/constants/paths reads it.
jest.mock('backend/constants/environment', () => ({
  isMac: true,
  isWindows: false,
  isLinux: false,
  isSnap: false
}))

jest.mock('backend/logger', () => ({
  getRunnerLogWriter: jest.fn().mockReturnValue({}),
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))

// quick 261024-cjq: the CrossOver location resolver is mocked with PLAIN
// functions closing over mutable state (they survive resetMocks). Default: a
// CrossOver at /Applications. Its own behaviour is covered by
// crossoverLocation.test.ts.
const CX_BIN_DIR =
  '/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin'
const cxState: { binDir: string | undefined } = { binDir: CX_BIN_DIR }
// 66.4-05: the locator is a plain fake over that state, handed to the code under test through
// the Steam bottle's deps.
const crossover = {
  resolveCrossoverBinDir: () => cxState.binDir
}
const { userHome } = createContainedHomeAppPaths()
const paths = { userHome }

const mockedExistsSync = existsSync as jest.Mock
const mockedGetNodefault = steamBottleConfigStore.get_nodefault as jest.Mock
const mockedSet = steamBottleConfigStore.set as jest.Mock

// The settings the injected config slice reads; each test points it at its own object.
const mockedGlobalConfigGet = jest.fn()
// 66.3-15: the bottle helpers are an instance over the suite's mocked store and config.
const steamBottle = createSteamBottle({
  stores: createTestStores({ steam: { steamBottleConfigStore } as never }),
  config: { getSettings: () => mockedGlobalConfigGet().getSettings() },
  crossover,
  paths
})

const defaultWine: WineInstallation = {
  bin: '/usr/bin/wine',
  name: 'Default Wine',
  type: 'wine'
}

describe('bottle.ts', () => {
  beforeEach(() => {
    cxState.binDir = CX_BIN_DIR
    mockedExistsSync.mockReset()
    mockedGetNodefault.mockReset()
    mockedGlobalConfigGet.mockReset()
    mockedSet.mockReset()

    // A sensible default so tests that don't care about GlobalConfig still have a valid
    // GameSettings to compose from.
    mockedGlobalConfigGet.mockReturnValue({
      getSettings: () => ({ wineVersion: defaultWine }) as GameSettings
    })
  })

  describe('getBottleDir / getBottleSteamappsDir', () => {
    test('getBottleDir joins userHome + CrossOver Bottles path + name', () => {
      const dir = getBottleDir(paths, 'GameLibSteam')
      expect(dir).toBe(
        `${userHome}/Library/Application Support/CrossOver/Bottles/GameLibSteam`
      )
    })

    test('getBottleSteamappsDir defaults to the x86 root when neither steam.exe path exists on disk', () => {
      mockedExistsSync.mockReturnValue(false)
      const dir = getBottleSteamappsDir(paths, 'GameLibSteam')
      expect(dir).toContain('drive_c/Program Files (x86)/Steam/steamapps')
      expect(dir).toContain('GameLibSteam')
    })
  })

  // ── GAP-17-PFX86-PATH: both-root resolver (win64 x86 layout vs win32 layout) ──
  describe('getBottleSteamappsDir — both prefix layouts', () => {
    test('win64 layout: resolves under "Program Files (x86)/Steam" when steam.exe exists there', () => {
      mockedExistsSync.mockImplementation((path: string) =>
        path.includes('Program Files (x86)/Steam/steam.exe')
      )

      expect(getBottleSteamappsDir(paths, 'GameLibSteam')).toBe(
        `${getBottleDir(paths, 'GameLibSteam')}/drive_c/Program Files (x86)/Steam/steamapps`
      )
    })

    test('win32 layout (self-heal): resolves under "Program Files/Steam" when steam.exe exists ONLY there (no x86 dir)', () => {
      mockedExistsSync.mockImplementation(
        (path: string) =>
          path.endsWith('/Program Files/Steam/steam.exe') ||
          path.includes('cxbottle.conf')
      )

      expect(getBottleSteamappsDir(paths, 'GameLibSteam')).toBe(
        `${getBottleDir(paths, 'GameLibSteam')}/drive_c/Program Files/Steam/steamapps`
      )
    })
  })

  describe('isBottleProvisioned', () => {
    test('returns true when cxbottle.conf exists', () => {
      mockedExistsSync.mockReturnValue(true)
      expect(isBottleProvisioned(paths, 'GameLibSteam')).toBe(true)
      expect(mockedExistsSync).toHaveBeenCalledWith(
        expect.stringContaining('cxbottle.conf')
      )
    })

    test('returns false when cxbottle.conf does not exist', () => {
      mockedExistsSync.mockReturnValue(false)
      expect(isBottleProvisioned(paths, 'GameLibSteam')).toBe(false)
    })

    test('defaults to the stored bottle name when none is passed', () => {
      mockedGetNodefault.mockReturnValue('StoredBottle')
      mockedExistsSync.mockReturnValue(true)
      steamBottle.isSteamBottleProvisioned()
      expect(mockedExistsSync).toHaveBeenCalledWith(
        expect.stringContaining('StoredBottle')
      )
    })

    test('defaults to DEFAULT_STEAM_BOTTLE_NAME when nothing is stored', () => {
      mockedGetNodefault.mockReturnValue(undefined)
      mockedExistsSync.mockReturnValue(false)
      steamBottle.isSteamBottleProvisioned()
      expect(mockedExistsSync).toHaveBeenCalledWith(
        expect.stringContaining(DEFAULT_STEAM_BOTTLE_NAME)
      )
    })
  })

  describe('sanitizeBottleName', () => {
    test('a clean name passes through unchanged', () => {
      expect(sanitizeBottleName('GameLibSteam')).toBe('GameLibSteam')
    })

    test('rejects a path-traversal sequence', () => {
      expect(sanitizeBottleName('a/../b')).toBeNull()
    })

    test('rejects forward slashes', () => {
      expect(sanitizeBottleName('foo/bar')).toBeNull()
    })

    test('rejects backslashes', () => {
      expect(sanitizeBottleName('foo\\bar')).toBeNull()
    })

    test('rejects a NUL byte', () => {
      expect(sanitizeBottleName('foo\0bar')).toBeNull()
    })

    test('rejects an empty/whitespace-only name', () => {
      expect(sanitizeBottleName('')).toBeNull()
      expect(sanitizeBottleName('   ')).toBeNull()
    })

    test('trims surrounding whitespace on an otherwise-clean name', () => {
      expect(sanitizeBottleName('  GameLibSteam  ')).toBe('GameLibSteam')
    })
  })

  describe('getSteamBottleSettings', () => {
    test('falls back to DEFAULT_STEAM_BOTTLE_NAME and the global default Wine when nothing is stored', () => {
      mockedGetNodefault.mockReturnValue(undefined)
      mockedGlobalConfigGet.mockReturnValue({
        getSettings: () =>
          ({
            wineVersion: defaultWine
          }) as GameSettings
      })

      const settings = steamBottle.getSteamBottleSettings()
      expect(settings.wineCrossoverBottle).toBe(DEFAULT_STEAM_BOTTLE_NAME)
      expect(settings.wineVersion).toEqual(defaultWine)
    })

    test('uses the stored wineVersion/wineCrossoverBottle when present', () => {
      const storedWine: WineInstallation = {
        bin: '/opt/crossover/bin/wine',
        name: 'CrossOver',
        type: 'crossover'
      }
      mockedGetNodefault.mockImplementation((key: string) => {
        if (key === 'wineVersion') return storedWine
        if (key === 'wineCrossoverBottle') return 'CustomBottle'
        return undefined
      })
      mockedGlobalConfigGet.mockReturnValue({
        getSettings: () =>
          ({
            wineVersion: defaultWine
          }) as GameSettings
      })

      const settings = steamBottle.getSteamBottleSettings()
      expect(settings.wineCrossoverBottle).toBe('CustomBottle')
      expect(settings.wineVersion).toEqual(storedWine)
    })

    // ── debug/steam-bottle-uninstall-reverts root-cause regression ──────────
    // A non-CrossOver wineVersion (typically Game Porting Toolkit, 'toolkit')
    // can end up persisted in steamBottleConfigStore (the install-form engine write, now Rust's).
    // setupWineEnvVars only wires CX_BOTTLE for type 'crossover' — any other
    // type routes the bottled Steam wine command through the wrong
    // WINEPREFIX entirely, so every delegated install/launch/uninstall fails
    // near-instantly. Mirrors getBridgeBottleSettings()'s existing D-UAT-24-06
    // test trio.
    const gptkStoredWine: WineInstallation = {
      bin: '/Users/example/Library/Application Support/GameLib/tools/game-porting-toolkit/Game-Porting-Toolkit-latest/Contents/Resources/wine/bin/wine64',
      name: 'Game-Porting-Toolkit-latest',
      type: 'toolkit'
    }

    test('root-cause regression: resolves a CrossOver WineInstallation (not the stored GPTK/toolkit engine) when CrossOver is present on disk', () => {
      mockedGetNodefault.mockImplementation((key: string) => {
        if (key === 'wineVersion') return gptkStoredWine
        return undefined
      })
      mockedGlobalConfigGet.mockReturnValue({
        getSettings: () => ({ wineVersion: defaultWine }) as GameSettings
      })
      mockedExistsSync.mockImplementation((path: string) =>
        path.endsWith('/CrossOver/bin/wine')
      )

      const settings = steamBottle.getSteamBottleSettings()

      expect(settings.wineVersion.type).toBe('crossover')
      expect(settings.wineVersion.bin).toMatch(/\/CrossOver\/bin\/wine$/)
      expect(settings.wineVersion.wineserver).toMatch(
        /\/CrossOver\/bin\/wineserver$/
      )
      expect(settings.wineVersion).not.toEqual(gptkStoredWine)
      expect(settings.wineVersion.type).not.toBe('toolkit')
    })

    test('root-cause regression: falls back to the stored GPTK/toolkit engine when CrossOver is absent from disk', () => {
      mockedGetNodefault.mockImplementation((key: string) => {
        if (key === 'wineVersion') return gptkStoredWine
        return undefined
      })
      mockedGlobalConfigGet.mockReturnValue({
        getSettings: () => ({ wineVersion: defaultWine }) as GameSettings
      })
      mockedExistsSync.mockReturnValue(false)

      const settings = steamBottle.getSteamBottleSettings()

      expect(settings.wineVersion).toEqual(gptkStoredWine)
    })

    test('root-cause regression: an already-crossover stored wineVersion is kept as-is (no needless re-resolution)', () => {
      const storedWine: WineInstallation = {
        bin: '/opt/crossover/bin/wine',
        name: 'CrossOver',
        type: 'crossover'
      }
      mockedGetNodefault.mockImplementation((key: string) => {
        if (key === 'wineVersion') return storedWine
        return undefined
      })
      mockedGlobalConfigGet.mockReturnValue({
        getSettings: () => ({ wineVersion: defaultWine }) as GameSettings
      })
      // If existsSync were consulted here it would resolve a DIFFERENT
      // CrossOver binary path than the already-correct stored one — assert
      // the stored value passes through untouched.
      mockedExistsSync.mockReturnValue(true)

      const settings = steamBottle.getSteamBottleSettings()

      expect(settings.wineVersion).toEqual(storedWine)
    })

    // ── 34.13 review A-20 ────────────────────────────────────────────────
    // library.ts's getBottleSteamappsRoot() calls this getter SOLELY for
    // `wineCrossoverBottle`, and that sits on readAcfState('bottle')'s hot
    // path: every install poll tick, every uninstall poll tick,
    // buildBottleInstalledMap, refreshInstallState. 539bc979c turned the
    // previously-tolerant `storedWineVersion ?? globalSettings.wineVersion`
    // into an UNGUARDED `.type` dereference, so a GlobalConfig.getSettings()
    // result without a wineVersion turns pure path resolution into a
    // TypeError propagating through the ACF readers. The sidecar's config
    // layer is a different code path from Electron's and this repo has
    // ledgered several hollow sidecar stubs. None of the three specs above
    // covers this — all three supply a wineVersion.
    test('A-20: does not throw when NEITHER a stored nor a global wineVersion exists, and still resolves the bottle name', () => {
      mockedGetNodefault.mockReturnValue(undefined)
      mockedGlobalConfigGet.mockReturnValue({
        getSettings: () => ({}) as GameSettings
      })
      mockedExistsSync.mockReturnValue(false)

      expect(() => steamBottle.getSteamBottleSettings()).not.toThrow()
      expect(steamBottle.getSteamBottleSettings().wineCrossoverBottle).toBe(
        DEFAULT_STEAM_BOTTLE_NAME
      )
    })

    test('A-20: with no wineVersion anywhere but CrossOver ON DISK, the getter still resolves CrossOver', () => {
      mockedGetNodefault.mockReturnValue(undefined)
      mockedGlobalConfigGet.mockReturnValue({
        getSettings: () => ({}) as GameSettings
      })
      mockedExistsSync.mockImplementation((path: string) =>
        path.endsWith('/CrossOver/bin/wine')
      )

      expect(steamBottle.getSteamBottleSettings().wineVersion.type).toBe(
        'crossover'
      )
    })

    // ── 34.13 review A-21, reversed by 96.3-18 (Pitfall 2, T-96.3-43) ──────
    // The getter used to PERSIST its CrossOver correction on every read, so the poll ticks
    // that resolve the bottle root wrote the store (the 2026-11-29 poll-tick todo). It is a
    // pure read now: the corrected engine is composed for the call and the row is left alone;
    // the Rust Play stores the correction once, at launch.
    test('A-21 (96.3-18): the getter composes its CrossOver correction and writes nothing', () => {
      mockedGetNodefault.mockImplementation((key: string) =>
        key === 'wineVersion' ? gptkStoredWine : undefined
      )
      mockedGlobalConfigGet.mockReturnValue({
        getSettings: () => ({ wineVersion: defaultWine }) as GameSettings
      })
      mockedExistsSync.mockImplementation((path: string) =>
        path.endsWith('/CrossOver/bin/wine')
      )

      const settings = steamBottle.getSteamBottleSettings()
      // Read twice: a second read finds the row still uncorrected and answers the same.
      const again = steamBottle.getSteamBottleSettings()

      expect(settings.wineVersion.type).toBe('crossover')
      expect(again).toEqual(settings)
      expect(mockedSet).not.toHaveBeenCalled()
    })

    test.each([
      ['an already-crossover stored engine', 'stored-crossover', true],
      ['CrossOver absent from disk', 'gptk', false],
      ['no engine stored or global', 'none', false]
    ])('never writes the store: %s', (_name, which, onDisk) => {
      const storedWine: WineInstallation = {
        bin: '/opt/crossover/bin/wine',
        name: 'CrossOver',
        type: 'crossover'
      }
      mockedGetNodefault.mockImplementation((key: string) => {
        if (key !== 'wineVersion') return undefined
        if (which === 'stored-crossover') return storedWine
        return which === 'gptk' ? gptkStoredWine : undefined
      })
      mockedGlobalConfigGet.mockReturnValue({
        getSettings: () =>
          (which === 'none' ? {} : { wineVersion: defaultWine }) as GameSettings
      })
      mockedExistsSync.mockReturnValue(onDisk)

      steamBottle.getSteamBottleSettings()

      expect(mockedSet).not.toHaveBeenCalled()
    })
  })

  // ── 24-04: dedicated bridge bottle provisioning ───────────────────────────
  describe('bridge bottle (24-04)', () => {
    test('DEFAULT_BRIDGE_BOTTLE_NAME is distinct from DEFAULT_STEAM_BOTTLE_NAME (Pitfall 1)', () => {
      expect(DEFAULT_BRIDGE_BOTTLE_NAME).not.toBe(DEFAULT_STEAM_BOTTLE_NAME)
      expect(DEFAULT_BRIDGE_BOTTLE_NAME).toBe('GameLibSteamBridge')
    })
  })
})

describe('createSteamBottle construction (66.3-15)', () => {
  test('construction reads and writes nothing', () => {
    const getStores = jest.fn(() => ({ steamBottleConfigStore }))
    const getSettings = jest.fn()
    mockedGetNodefault.mockReset()
    mockedSet.mockReset()

    createSteamBottle({
      crossover,
      paths,
      stores: {
        get steam() {
          return getStores() as never
        }
      } as never,
      config: { getSettings }
    })

    expect(getStores).not.toHaveBeenCalled()
    expect(getSettings).not.toHaveBeenCalled()
    expect(mockedGetNodefault).not.toHaveBeenCalled()
    expect(mockedSet).not.toHaveBeenCalled()
  })

  test('two instances over different stores never share state', () => {
    const other = {
      get: jest.fn(),
      get_nodefault: jest.fn().mockReturnValue({ bin: '/other/wine' }),
      set: jest.fn()
    }
    const second = createSteamBottle({
      crossover,
      paths,
      stores: createTestStores({
        steam: { steamBottleConfigStore: other } as never
      }),
      config: { getSettings: () => ({}) as never }
    })
    mockedGetNodefault.mockReturnValue({ bin: '/first/wine' })

    expect(steamBottle.persistedWineBins()).toEqual(['/first/wine'])
    expect(second.persistedWineBins()).toEqual(['/other/wine'])
  })

  test('the deps are required: constructing without stores is a type error', () => {
    // @ts-expect-error stores and config have no default; there is no static fallback holder
    const build = () => createSteamBottle({})
    // Reading through the missing stores fails at first use, never silently against a global.
    expect(build().persistedWineBins).toThrow()
  })
})
