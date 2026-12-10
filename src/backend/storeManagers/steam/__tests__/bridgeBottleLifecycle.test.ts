/**
 * Unit tests for the dedicated Steam CrossOver bottle foundation module
 * (Phase 17 Plan 02) — path resolution, the provisioned-state signal, the
 * T-17-01 sanitizer chokepoint, and the GameSettings composition helper.
 *
 * Mock strategy follows steam/__tests__/games.test.ts:
 *  - resetMocks: true in jest.config means mock implementations must be
 *    re-established in each test
 *  - graceful-fs mocked (existsSync) — no real filesystem access
 */
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { createFakeBottleRust } from 'backend/testUtils/fakeBottleRust'
import { setSteamEngineSelection } from '../engine/engineSync'
import {
  RUST_ENGINE_BOTTLE_REMOVE_BRIDGE,
  RUST_STEAMBRIDGE_REDIST_INSTALL,
  RUST_SAFETY_CHECK_REMOVAL,
  RUST_SAFETY_REMOVE_TREE
} from 'common/types/sidecarTransport'
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync
} from 'graceful-fs'
// Real (unmocked) fs — used ONLY to grep bottle.ts's own source text for the
// R6 "no Windows Steam installer reference in provisionBridgeBottle" guard
// below. Distinct local name so it never collides with the mocked
// `graceful-fs` `readFileSync` import above (manifest.test.ts precedent).
import { readFileSync as readRealFile } from 'node:fs'
import { join as joinPath } from 'node:path'
import { createContainedHomeAppPaths } from 'backend/testUtils/testAppPaths'
import { downloadFile } from 'backend/utils'
import { getBottleDir } from 'backend/enginewine/twin'
import {
  createTestManagers,
  createTestStores
} from 'backend/testUtils/testServices'
import { fakeSafetyRustInvoke } from 'backend/testUtils/fakeSafetyRust'
import type { RequestRustInvoke } from 'backend/host'
import { createSteamBottle, bottleWineArch } from '../bottle'
import {
  removePerGameBridgeBottle,
  bridgeRemovalFacts,
  installBridgeSharedRedists,
  type BottleRemovalDeps
} from '../bridgeBottleLifecycle'
import { getBridgeBottleSettings } from '../bridgeBottle'
import type { DrmBridgeRunner } from '../bridgeBottle'
import { createTestSteamLaunchRuntime } from 'backend/testUtils/testSteamLaunchRuntime'
import { logInfo, logWarning } from 'backend/logger'
import { createGlobalTimerClock } from 'backend/testUtils/globalTimerClock'
const setEngineSelection = setSteamEngineSelection
const clearEngineSelection = (key: string) => engineSelectionView.clear(key)
import type { NonCrossoverSelection } from 'common/types/engine'
import type { WineInstallation, GameSettings } from 'common/types'
import type { ManagerDeps, Stores } from 'backend/services/types'

const { steamBottleConfigStore } =
  jest.requireMock<Stores['steam']>('../stores')

jest.mock('graceful-fs', () => ({
  existsSync: jest.fn(),
  mkdirSync: jest.fn(),
  readdirSync: jest.fn(),
  readFileSync: jest.fn(),
  rmSync: jest.fn()
}))

jest.mock('../stores', () => ({
  steamBottleConfigStore: {
    get: jest.fn(),
    get_nodefault: jest.fn(),
    set: jest.fn()
  }
}))

jest.mock('backend/utils', () => ({
  downloadFile: jest.fn()
}))

// GAP C (17-16): force isMac true so the macOS raise poll loop is exercised
// deterministically on every host (the loop is dynamically imported by
// bottle.ts). isSnap is provided for the environment consumers.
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
// the engine-runtime slice (a fresh selection registry per suite).
const crossover = {
  resolveCrossoverBinDir: () => cxState.binDir,
  resolveCrossoverBinDirAsync: () => Promise.resolve(cxState.binDir)
}
// 87-42: the selections the bridge reads are the process-wide view. The bottle kill, removal, creation and markers are
// Rust's, answered here by `fakeBottleRust`, which records the calls (a case that needs another answer scripts it).
const bottleRustOthers: Record<string, (arg: unknown) => unknown> = {}
const bottleRust = createFakeBottleRust({
  others: bottleRustOthers,
  crossoverBinDir: () => cxState.binDir
})
beforeEach(() => {
  bottleRust.calls.length = 0
  for (const key of Object.keys(bottleRustOthers)) delete bottleRustOthers[key]
})
// One per-boot Steam launch runtime for this suite, on the global-timer clock so jest fake timers drive it (66.4-06).
const steamLaunchRuntime = createTestSteamLaunchRuntime({
  clock: createGlobalTimerClock()
})
const { setDrmBridgeRunner, clearDrmBridgeRunner } =
  steamLaunchRuntime.drmRunners
const { userHome } = createContainedHomeAppPaths()
const paths = { userHome }

const mockedExistsSync = existsSync as jest.Mock
const mockedMkdirSync = mkdirSync as jest.Mock
const mockedReaddirSync = readdirSync as jest.Mock
const mockedReadFileSync = readFileSync as jest.Mock
const mockedRmSync = rmSync as jest.Mock
const mockedGetNodefault = steamBottleConfigStore.get_nodefault as jest.Mock
const mockedSet = steamBottleConfigStore.set as jest.Mock

// The settings the injected config slice reads; each test points it at its own object.
const mockedGlobalConfigGet = jest.fn()
// 66.3-15: the bottle helpers are an instance over the suite's mocked store and config.
const steamBottle = createSteamBottle({
  paths,
  stores: createTestStores({ steam: { steamBottleConfigStore } as never }),
  config: { getSettings: () => mockedGlobalConfigGet().getSettings() },
  crossover
})
// The config slice the lifecycle guards and the settings resolvers read (66.3-08), through the mock.
const bridgeDeps = {
  config: { getSettings: () => mockedGlobalConfigGet().getSettings() },
  steamBottle,
  paths,
  steamLaunchRuntime
}
// Recording fakes handed to the code under test through its deps slice (66.1 R5).
const mockedSpawnAsync = jest.fn()
// Phase 82: the removal asks the Rust guard first; every manager answers an empty library so the
// known-installs list reads, and the fake answers the two safety channels (`yes` unless a case says so).
const emptyLibraries = Object.fromEntries(
  Object.entries(createTestManagers().library).map(([runner, manager]) => [
    runner,
    { ...manager, getListOfGames: () => [] }
  ])
) as unknown as ManagerDeps['libraryManagers']
// One transport on the deps: the two safety channels go to the safety fake, every other channel to the bottle fake.
const withSafety = (
  safetyRustInvoke: RequestRustInvoke = fakeSafetyRustInvoke().requestRustInvoke
) =>
  ({
    spawnAsync: mockedSpawnAsync,
    config: bridgeDeps.config,
    steamBottle,
    paths,
    steamLaunchRuntime,
    libraryManagers: emptyLibraries,
    requestRustInvoke: ((channel: string, args: unknown[]) =>
      channel === RUST_SAFETY_CHECK_REMOVAL ||
      channel === RUST_SAFETY_REMOVE_TREE
        ? (safetyRustInvoke as (c: string, a: unknown[]) => unknown)(
            channel,
            args
          )
        : (
            bottleRust.requestRustInvoke as (c: string, a: unknown[]) => unknown
          )(channel, args)) as RequestRustInvoke
  }) as unknown as BottleRemovalDeps & {
    config: { getSettings(): GameSettings }
  }
const spawnDeps = withSafety()
const mockedDownloadFile = downloadFile as jest.Mock
const mockedRunWineCommand = jest.fn()

const defaultWine: WineInstallation = {
  bin: '/usr/bin/wine',
  name: 'Default Wine',
  type: 'wine'
}

describe('bottle.ts', () => {
  beforeEach(() => {
    cxState.binDir = CX_BIN_DIR
    mockedExistsSync.mockReset()
    mockedMkdirSync.mockReset()
    mockedReaddirSync.mockReset()
    mockedReadFileSync.mockReset()
    mockedRmSync.mockReset()
    mockedGetNodefault.mockReset()
    mockedGlobalConfigGet.mockReset()
    mockedSet.mockReset()
    mockedSpawnAsync.mockReset()
    mockedDownloadFile.mockReset()
    mockedRunWineCommand.mockReset()

    // Sensible defaults so provisionBottle()/dispatch tests that don't care
    // about GlobalConfig still have a valid GameSettings to compose from.
    mockedGlobalConfigGet.mockReturnValue({
      getSettings: () => ({ wineVersion: defaultWine }) as GameSettings
    })
    mockedSpawnAsync.mockResolvedValue({ code: 0, stdout: '', stderr: '' })
    mockedDownloadFile.mockResolvedValue(undefined)
    mockedRunWineCommand.mockResolvedValue({ stdout: '', stderr: '', code: 0 })
    // Default cxbottle.conf contents to a win64 prefix so the new
    // GAP-17-CEF-RENDER pre-guard in provisionBottle() (bottleWineArch check)
    // never fires unless a test explicitly arranges a win32 conf string.
    mockedReadFileSync.mockReturnValue('"WineArch" = "win64"')
  })

  // GAP C (17-16): several tests fire `void raiseInstallerWindow(...)` /
  // `void raiseBottledGameWindow(...)` indirectly (provisionBottle step 7,
  // the install/launch dispatch). Cancel any in-flight raise loop after every
  // test so its ~18s poll cannot survive teardown, keep the worker alive, or
  // fire a dynamic import post-teardown. Restore real timers for the fake-timer
  // leak test.
  afterEach(() => {
    steamLaunchRuntime.raiser.cancelRaiseLoops()
    jest.useRealTimers()
  })

  describe('bridge bottle (24-04)', () => {
    test('provisionBridgeBottle source contains NO SteamSetup.exe / STEAM_SETUP_EXE_URL reference (R6 grep guard)', () => {
      const source = readRealFile(
        joinPath(__dirname, '../bridgeBottleLifecycle.ts'),
        'utf8'
      )
      const fnStart = source.indexOf(
        'export async function provisionBridgeBottle'
      )
      expect(fnStart).toBeGreaterThan(-1)
      // installBridgeSharedRedists follows it in bridgeBottleLifecycle.ts — slicing up to
      // that export isolates exactly its own source text (docstring + body).
      const fnEnd = source.indexOf(
        'export async function installBridgeSharedRedists'
      )
      expect(fnEnd).toBeGreaterThan(fnStart)
      const fnSource = source.slice(fnStart, fnEnd)
      expect(fnSource).not.toContain('SteamSetup.exe')
      expect(fnSource).not.toContain('STEAM_SETUP_EXE_URL')
    })

    // quick/261016-u1w (D-D), 95.1-15: the removal runs in Rust (`engine_bottle_remove_bridge`; its behaviour is held
    // by the bottle_remove goldens and the engine's real-tree tests). What is tested here is the adapter: what it
    // sends, how each answer maps, and that it deletes, spawns and guards nothing itself.
    describe('removePerGameBridgeBottle (the adapter over engine_bottle_remove_bridge)', () => {
      type Sent = {
        appId: string
        knownInstalls: unknown[] | null
        selfKey?: string | null
        protectedRoots: string[]
        protectedNames: string[]
      }
      const removeCalls = () =>
        bottleRust.calls.filter(
          (c) => c.channel === RUST_ENGINE_BOTTLE_REMOVE_BRIDGE
        )
      const script = (reply: unknown) => {
        bottleRustOthers[RUST_ENGINE_BOTTLE_REMOVE_BRIDGE] = () => reply
      }

      beforeEach(() => {
        mockedGetNodefault.mockReturnValue(undefined)
        mockedGlobalConfigGet.mockReturnValue({
          getSettings: () => ({ wineVersion: defaultWine }) as GameSettings
        })
      })

      test('sends the appId and the guard facts, with no bottle name and no path', async () => {
        mockedGetNodefault.mockImplementation((key: string) =>
          key === 'bottleName' ? '  MyPhase17Bottle  ' : undefined
        )
        mockedGlobalConfigGet.mockReturnValue({
          getSettings: () =>
            ({
              wineVersion: defaultWine,
              wineCrossoverBottle: ' SharedBottle '
            }) as GameSettings
        })
        script({ outcome: 'removed' })

        await removePerGameBridgeBottle(spawnDeps, '206040')

        expect(removeCalls()).toHaveLength(1)
        const sent = removeCalls()[0]?.arg as Sent
        expect(Object.keys(sent).sort()).toEqual([
          'appId',
          'knownInstalls',
          'protectedNames',
          'protectedRoots',
          'selfKey'
        ])
        expect(sent.appId).toBe('206040')
        expect(sent.selfKey).toBe('steam:206040')
        expect(sent.knownInstalls).toEqual([])
        expect(Array.isArray(sent.protectedRoots)).toBe(true)
        expect(sent.protectedNames).toEqual(['MyPhase17Bottle', 'SharedBottle'])
        expect(JSON.stringify(sent)).not.toContain('GameLibSteamBridge')
      })

      test('sends no protected name when none is stored or set', async () => {
        script({ outcome: 'absent' })

        await removePerGameBridgeBottle(spawnDeps, '206040')

        expect((removeCalls()[0]?.arg as Sent).protectedNames).toEqual([])
      })

      test('forwards a known-installs list that could not be read as null, never as an empty list (T-95.1-24)', async () => {
        script({ outcome: 'refused', reason: 'known-installs-unreadable' })
        const unreadable = {
          ...spawnDeps,
          libraryManagers: Object.fromEntries(
            Object.entries(emptyLibraries).map(([runner, manager]) => [
              runner,
              {
                ...manager,
                getListOfGames: () => {
                  throw new Error('manager down')
                }
              }
            ])
          )
        } as unknown as typeof spawnDeps

        const result = await removePerGameBridgeBottle(unreadable, '206040')

        expect((removeCalls()[0]?.arg as Sent).knownInstalls).toBeNull()
        expect(result).toEqual({
          status: 'refused',
          reason: 'known-installs-unreadable'
        })
      })

      test('bridgeRemovalFacts, the one builder the removal and the install driver share, keeps null for facts that could not be read (T-95.2-23)', () => {
        const unreadable = {
          ...spawnDeps,
          libraryManagers: Object.fromEntries(
            Object.entries(emptyLibraries).map(([runner, manager]) => [
              runner,
              {
                ...manager,
                getListOfGames: () => {
                  throw new Error('manager down')
                }
              }
            ])
          )
        } as unknown as typeof spawnDeps

        expect(
          bridgeRemovalFacts(unreadable, '206040').knownInstalls
        ).toBeNull()
        expect(bridgeRemovalFacts(spawnDeps, '206040').knownInstalls).toEqual(
          []
        )
      })

      test.each([
        [{ outcome: 'removed' }, { status: 'removed' }],
        [{ outcome: 'absent' }, { status: 'absent' }],
        [
          { outcome: 'refused', reason: 'rust-invoke-failed' },
          { status: 'refused', reason: 'rust-invoke-failed' }
        ],
        [
          {
            outcome: 'refused',
            reason: 'nested-known-install',
            otherKey: 'gog:gog-1'
          },
          {
            status: 'refused',
            reason: 'nested-known-install',
            otherKey: 'gog:gog-1'
          }
        ],
        [
          { outcome: 'invalid', reason: 'protected-name' },
          {
            status: 'error',
            error:
              'Bottle removal for app 206040 did not complete (protected-name)'
          }
        ],
        [
          { outcome: 'failed', reason: 'guard-objects-after-cxbottle' },
          {
            status: 'error',
            error:
              'Bottle removal for app 206040 did not complete (guard-objects-after-cxbottle)'
          }
        ]
      ])('maps the Rust answer %j to %j', async (reply, expected) => {
        script(reply)

        const result = await removePerGameBridgeBottle(spawnDeps, '206040')

        expect(result).toEqual(expected)
      })

      test.each(['', 'abc', '../1', '206040/..', ' '])(
        'forwards an invalid appId %j to Rust verbatim and answers its invalid outcome as an error',
        async (appId) => {
          script({ outcome: 'invalid', reason: 'bad-app-id' })

          const result = await removePerGameBridgeBottle(spawnDeps, appId)

          expect((removeCalls()[0]?.arg as Sent).appId).toBe(appId)
          expect(result.status).toBe('error')
        }
      )

      test('a rejection answers a path-free error and does not throw', async () => {
        bottleRustOthers[RUST_ENGINE_BOTTLE_REMOVE_BRIDGE] = () => {
          throw new Error('/Users/someone/Library/Bottles/secret failed')
        }

        const result = await removePerGameBridgeBottle(spawnDeps, '206040')

        expect(result).toEqual({
          status: 'error',
          error: 'Bottle removal answered unexpectedly'
        })
      })

      test.each([
        [null],
        ['removed'],
        [{}],
        [{ outcome: 'weird' }],
        [{ outcome: 'refused' }]
      ])(
        'an unexpected reply %j answers an error and does not throw',
        async (reply) => {
          script(reply)

          const result = await removePerGameBridgeBottle(spawnDeps, '206040')

          expect(result).toEqual({
            status: 'error',
            error: 'Bottle removal answered unexpectedly'
          })
        }
      )

      test('a fact that cannot be gathered answers an error and does not throw', async () => {
        mockedGlobalConfigGet.mockReturnValue({
          getSettings: () => {
            throw new Error('settings unreadable')
          }
        })
        script({ outcome: 'removed' })

        const result = await removePerGameBridgeBottle(spawnDeps, '206040')

        expect(result.status).toBe('error')
        expect(removeCalls()).toHaveLength(0)
      })

      test('deletes, spawns and guards nothing in TS: only the one Rust call, no safety channel, no spawn, no rmSync', async () => {
        mockedExistsSync.mockReturnValue(true)
        script({ outcome: 'removed' })

        const result = await removePerGameBridgeBottle(spawnDeps, '206040')

        expect(result).toEqual({ status: 'removed' })
        expect(bottleRust.calls.map((c) => c.channel)).toEqual([
          RUST_ENGINE_BOTTLE_REMOVE_BRIDGE
        ])
        expect(mockedSpawnAsync).not.toHaveBeenCalled()
        expect(mockedRmSync).not.toHaveBeenCalled()
      })

      test('source holds no deletion, spawn or guard call, and no reference to the Windows Steam installer', () => {
        const source = readRealFile(
          joinPath(__dirname, '../bridgeBottleLifecycle.ts'),
          'utf8'
        )
        const fnStart = source.indexOf(
          'export async function removePerGameBridgeBottle'
        )
        const fnEnd = source.indexOf(
          'Stop-button counterpart of removePerGameBridgeBottle'
        )
        expect(fnStart).toBeGreaterThan(-1)
        expect(fnEnd).toBeGreaterThan(fnStart)
        const fnSource = source.slice(fnStart, fnEnd)
        for (const token of [
          '--delete',
          'spawnAsync',
          'rmSync',
          'guardedRemoveTree',
          'checkRemoval',
          'killBottleWineServer',
          'SteamSetup.exe',
          'STEAM_SETUP_EXE_URL'
        ]) {
          expect(fnSource).not.toContain(token)
        }
      })
    })
  })
})

describe('Phase 59 engine registry', () => {
  const pinned: NonCrossoverSelection = {
    kind: 'pinned',
    pinId: 'pin-1',
    reason: 'cx-missing',
    wineBin: '/pins/bin/wine',
    wineserverBin: '/pins/bin/wineserver',
    label: 'Pinned Wine',
    version: '9.0',
    dxvk: { dir: '/pins/dxvk', version: '2.4' }
  }
  const bottle = 'GameLibSteamBridge-620'

  beforeAll(() => {
    cxState.binDir = CX_BIN_DIR
  })

  beforeEach(() => {
    mockedExistsSync.mockReset()
    mockedExistsSync.mockImplementation((p: string) =>
      String(p).startsWith('/pins/')
    )
    mockedGetNodefault.mockReset()
    mockedSpawnAsync.mockReset()
    mockedSpawnAsync.mockResolvedValue({ code: 0, stdout: '', stderr: '' })
    mockedGlobalConfigGet.mockReset()
    mockedGlobalConfigGet.mockReturnValue({
      getSettings: () =>
        ({
          wineVersion: defaultWine,
          enviromentOptions: [
            { key: 'USER', value: 'mac' },
            { key: 'WINEPREFIX', value: '/x' },
            { key: 'CX_BOTTLE', value: 'x' },
            { key: 'CX_ROOT', value: 'x' },
            { key: 'WINELOADER', value: 'x' },
            { key: 'WINESERVER', value: 'x' },
            { key: 'WINEDEBUG', value: '+all' },
            { key: 'FOO', value: 'bar' }
          ]
        }) as unknown as GameSettings
    })
    clearEngineSelection('620')
    clearDrmBridgeRunner('620')
  })
  afterEach(() => {
    clearEngineSelection('620')
    clearDrmBridgeRunner('620')
  })

  test('unregistered: stock CrossOver settings', () => {
    const s = getBridgeBottleSettings(bridgeDeps, '620')
    expect(s.wineVersion.type).not.toBe('wine-staging')
    expect(s.wineVersion.bin).not.toBe(pinned.wineBin)
  })

  test('pinned selection yields wine settings with USER=crossover', () => {
    expect(setEngineSelection('620', pinned)).toBe(true)
    const s = getBridgeBottleSettings(bridgeDeps, '620')
    expect(s.wineVersion).toEqual({
      type: 'wine',
      bin: pinned.wineBin,
      wineserver: pinned.wineserverBin,
      name: pinned.label
    })
    expect(s.winePrefix).toBe(getBottleDir(paths, bottle))
    expect(s.wineCrossoverBottle).toBe(bottle)
    expect(s.autoInstallDxvk).toBe(false)
    expect(s.autoInstallDxvkNvapi).toBe(false)
    expect(s.autoInstallVkd3d).toBe(false)
    const env = s.enviromentOptions
    for (const [k, v] of [
      ['USER', 'crossover'],
      ['WINEDEBUG', '-all'],
      ['MVK_CONFIG_LOG_LEVEL', '0']
    ]) {
      expect(env.filter((e) => e.key === k)).toEqual([{ key: k, value: v }])
    }
    expect(env.map((e) => e.key)).toEqual(
      expect.not.arrayContaining(['WINEPREFIX', 'CX_BOTTLE', 'CX_ROOT'])
    )
    expect(env).toContainEqual({ key: 'FOO', value: 'bar' })
  })

  test('wine-manager selection dispatches like a pinned one', () => {
    const wm: NonCrossoverSelection = {
      ...pinned,
      kind: 'wine-manager',
      managerVersion: 'Wine-9',
      reason: 'override'
    } as NonCrossoverSelection
    expect(setEngineSelection('620', wm)).toBe(true)
    expect(getBridgeBottleSettings(bridgeDeps, '620').wineVersion.bin).toBe(
      pinned.wineBin
    )
  })

  test('crossover selection stays on the stock path', () => {
    setEngineSelection('620', {
      kind: 'crossover',
      reason: 'override',
      crossoverBuild: '24',
      binDir: CX_BIN_DIR
    })
    expect(getBridgeBottleSettings(bridgeDeps, '620').wineVersion.bin).not.toBe(
      pinned.wineBin
    )
  })

  test('DRM runner wins over an engine registration', () => {
    setEngineSelection('620', pinned)
    const drmRunner = {
      cxRoot: '/drm/cx',
      wineBin: '/drm/cx/bin/wine',
      wineserverBin: '/drm/cx/bin/wineserver',
      wineloaderBin: '/drm/cx/bin/wineloader',
      crossoverBuild: '24'
    } as unknown as DrmBridgeRunner
    mockedExistsSync.mockReturnValue(true)
    if (setDrmBridgeRunner('620', drmRunner)) {
      expect(
        getBridgeBottleSettings(bridgeDeps, '620').wineVersion.bin
      ).not.toBe(pinned.wineBin)
    }
  })

  test('registration is rejected for bad appId or missing binaries', () => {
    expect(setEngineSelection('abc', pinned)).toBe(false)
    mockedExistsSync.mockReturnValue(false)
    expect(setEngineSelection('620', pinned)).toBe(false)
    mockedExistsSync.mockImplementation((p: string) =>
      String(p).startsWith('/pins/')
    )
    expect(getBridgeBottleSettings(bridgeDeps, '620').wineVersion.bin).not.toBe(
      pinned.wineBin
    )
  })

  test('clearEngineSelection restores stock settings', () => {
    setEngineSelection('620', pinned)
    clearEngineSelection('620')
    expect(getBridgeBottleSettings(bridgeDeps, '620').wineVersion.bin).not.toBe(
      pinned.wineBin
    )
  })

  test('a minimal win64 conf reads back as win64 (Pitfall 7)', () => {
    mockedReadFileSync.mockReturnValue(
      '[Bottle]\n"BottleID" = "A"\n"WineArch" = "win64"\n'
    )
    expect(bottleWineArch(paths, 'GameLibSteamBridge-620')).toBe('win64')
  })
})

// 95.1-17: the shared-redist adapter Play, the install and the update follow-ups call. One scripted Rust call, never a
// rejection back to the caller.
describe('installBridgeSharedRedists (95.1-17)', () => {
  const bottleSettings = {
    wineCrossoverBottle: 'GameLibSteamBridge-620'
  } as GameSettings
  const calls: { channel: string; args: unknown[] }[] = []
  let answer: () => unknown
  const transport = (): Parameters<typeof installBridgeSharedRedists>[0] => ({
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push({ channel, args })
      return Promise.resolve().then(answer)
    }) as RequestRustInvoke,
    steamLaunchRuntime
  })

  beforeEach(() => {
    calls.length = 0
    answer = () => ({ status: 'settled', installed: [], failed: [] })
  })
  afterEach(() => clearDrmBridgeRunner('620'))

  test('Play: one call with the appId, the bottle settings and allowLogon false, and no wineserverBinDir', async () => {
    await installBridgeSharedRedists(transport(), '620', bottleSettings)
    expect(calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_REDIST_INSTALL,
        args: [{ appId: '620', bottleSettings, allowLogon: false }]
      }
    ])
    expect(logInfo).toHaveBeenCalledTimes(1)
  })

  test('the install and update path asks for allowLogon true', async () => {
    await installBridgeSharedRedists(transport(), '620', bottleSettings, {
      allowLogon: true
    })
    expect(calls[0]?.args).toEqual([
      { appId: '620', bottleSettings, allowLogon: true }
    ])
  })

  test('wineserverBinDir appears only when a DRM runner is registered', async () => {
    const runnerDir = '/gl/steam-bridge/drm/runners/crossover-24.0.0'
    const cxRoot = `${runnerDir}/CrossOver`
    expect(
      setDrmBridgeRunner('620', {
        crossoverBuild: '24.0.0',
        runnerDir,
        cxRoot,
        wrapperBin: `${cxRoot}/bin/wine`,
        wineloaderBin: `${cxRoot}/bin/wineloader`,
        wineserverBin: `${cxRoot}/bin/wineserver`,
        windowsDllDir: `${cxRoot}/lib/wine/x86_64-windows`,
        unixDllDir: `${cxRoot}/lib/wine/x86_64-unix`
      })
    ).toBe(true)
    await installBridgeSharedRedists(transport(), '620', bottleSettings)
    expect(calls[0]?.args).toEqual([
      {
        appId: '620',
        bottleSettings,
        allowLogon: false,
        wineserverBinDir: `${cxRoot}/bin`
      }
    ])
  })

  test('a rejection resolves and logs the launch carries on', async () => {
    answer = () => {
      throw new Error('steambridge:not-ready the shell has not booted')
    }
    await expect(
      installBridgeSharedRedists(transport(), '620', bottleSettings)
    ).resolves.toBeUndefined()
    expect(logWarning).toHaveBeenCalledWith(
      'Steam 620: shared redist step failed, launching anyway: steambridge:not-ready',
      'Steam'
    )
  })

  test.each([
    ['a path first', '/Users/someone/Library/bottle failed'],
    ['a windows path first', 'C:\\Users\\someone\\bottle failed'],
    ['a word over 64 characters', `${'a'.repeat(65)} failed`],
    ['no words at all', '   ']
  ])('a rejection with %s logs only the word failed', async (_, message) => {
    answer = () => {
      throw new Error(message)
    }
    await installBridgeSharedRedists(transport(), '620', bottleSettings)
    expect(logWarning).toHaveBeenCalledWith(
      'Steam 620: shared redist step failed, launching anyway: failed',
      'Steam'
    )
  })

  test('an unexpected reply shape resolves and logs', async () => {
    answer = () => ({ status: 'aborted' })
    await expect(
      installBridgeSharedRedists(transport(), '620', bottleSettings)
    ).resolves.toBeUndefined()
    expect(logWarning).toHaveBeenCalledWith(
      expect.stringContaining('shared redist step unsettled'),
      'Steam'
    )
  })

  test('an unsettled answer is a warning, a skipped one is not', async () => {
    answer = () => ({ status: 'skipped', installed: [], failed: [] })
    await installBridgeSharedRedists(transport(), '620', bottleSettings)
    expect(logWarning).not.toHaveBeenCalled()
    answer = () => ({ status: 'unsettled', installed: [], failed: ['228990'] })
    await installBridgeSharedRedists(transport(), '620', bottleSettings)
    expect(logWarning).toHaveBeenCalledWith(
      'Steam 620: shared redist step unsettled (0 installed, 1 failed)',
      'Steam'
    )
  })
})
