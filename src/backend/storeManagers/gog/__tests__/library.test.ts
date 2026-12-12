import { join as joinPath } from 'node:path'
import { createTestManagerDeps } from 'backend/testUtils/testServices'
import { createTestOnlineMonitor } from 'backend/testUtils/testOnlineMonitor'
import type { GOGManagerDeps } from '../library'
/**
 * Regression coverage for debug/gog-spawn-reduction.md fixes 2 and 4.
 *
 * Fix 2: `GOGLibraryManager.refresh()` used to fetch credentials, then call
 * `getGalaxyLibrary()`, which independently re-fetched them -- live-log-confirmed as
 * TWO `gogdl auth`-class spawns 4s apart in a single refresh cycle. `getGalaxyLibrary()`'s
 * pagination recursion also re-derived credentials on every page. These tests pin the
 * fix: credentials are fetched once by `refresh()` and threaded through
 * `getGalaxyLibrary()` (including every recursive pagination call), never re-fetched.
 *
 * Fix 4: `getInstallInfo()` used to call `GOGUser.getCredentials()` purely as a login
 * gate -- the returned value was never used anywhere else in the function, and the
 * downstream `gogdl info` CLI call manages its own auth independently from the same
 * auth-config-path file. These tests pin the fix: the gate is now `GOGUser.isLoggedIn()`
 * (a synchronous local config read, zero subprocess spawns), and `getCredentials()` is
 * never called from `getInstallInfo()`.
 *
 * Mock strategy mirrors user.test.ts: `resetMocks: true` in this project's jest.config
 * means all mock implementations must be re-established in beforeEach. `../index` (the
 * storeManagers map) is mocked out entirely -- importing it for real pulls in every
 * store manager (including SteamLibraryManager) and hits the circular-dependency trap
 * documented in gog/user.ts's own load-bearing comments.
 */

const mockGetCredentials = jest.fn()
const mockIsLoggedIn = jest.fn()

jest.mock('backend/macArch/recovery', () => ({
  recordedMacArch: jest.fn(),
  scheduleMacArchSweep: jest.fn(),
  checkInstalledMacArch: jest.fn(),
  // The test misc runtime builds its prompt chain from this factory.
  createMacArchPromptChain: jest.fn()
}))

jest.mock('../user', () => ({
  GOGUser: {
    getCredentials: mockGetCredentials,
    isLoggedIn: mockIsLoggedIn,
    logout: jest.fn(),
    getUserDetails: jest.fn()
  }
}))

jest.mock('backend/logger', () => ({
  logInfo: jest.fn(),
  logError: jest.fn(),
  logWarning: jest.fn(),
  logDebug: jest.fn(),
  getRunnerLogWriter: jest.fn(() => ({ logInfo: jest.fn() })),
  LogPrefix: { Gog: 'Gog', ExtraGameInfo: 'ExtraGameInfo' }
}))

const mockIsOnline = jest.fn(() => true)

const mockCallRunner = jest.fn()

// See the note above `mockPrivateBranchesStoreGet` -- `resetMocks: true` wipes this
// factory-time default too. Default is (re)installed in beforeEach below instead.
const mockGetGOGdlBin = jest.fn()
jest.mock('../../../utils', () => ({
  getGOGdlBin: () => mockGetGOGdlBin(),
  getFileSize: jest.fn(() => 0),
  axiosClient: { get: jest.fn() }
}))

// Plain `jest.fn(() => ...)` defaults at factory time do NOT survive: this suite's
// jest.config.js sets `resetMocks: true`, which wipes any implementation configured at
// factory time before the FIRST test even runs (see user.test.ts's identical note on
// `mockConfigStoreGetNodefault`). Defaults are (re)installed in beforeEach below instead
// -- declared as bare `jest.fn()` here (rather than `jest.fn(() => [])`) so TS infers a
// variadic signature that `(...a) => mockX(...a)` can spread into below.
const mockLibraryStoreGet = jest.fn()
const mockInstalledGamesStoreGet = jest.fn()
const mockInstalledGamesStoreSet = jest.fn()
const mockInstallInfoStoreHas = jest.fn()
const mockInstallInfoStoreGet = jest.fn()
const mockPrivateBranchesStoreGet = jest.fn()
// finding A1 LEG 1 (quick-260907-odi): promoted `configStore`/`playtimeSyncQueue` from bare
// jest.fn()s at the factory to the same delegating-arrow convention as the mocks above, so
// `beforeEach` can back them with real behaviour. Verified at planning time: no existing test in
// this file references either export before this change, so this promotion cannot disturb the
// three pre-existing describe blocks.
const mockPlaytimeHas = jest.fn()
const mockPlaytimeGet = jest.fn()
const mockPlaytimeSet = jest.fn()
const mockPlaytimeDelete = jest.fn()
const mockConfigStoreGetNodefault = jest.fn()
const fakeGogStores = {
  libraryStore: {
    get: (...a: unknown[]) => mockLibraryStoreGet(...a),
    set: jest.fn(),
    // The fakes never see a clear, so a refresh pass over them runs once.
    clearGeneration: 0
  },
  installedGamesStore: {
    get: (...a: unknown[]) => mockInstalledGamesStoreGet(...a),
    set: (...a: unknown[]) => mockInstalledGamesStoreSet(...a)
  },
  installInfoStore: {
    has: (...a: unknown[]) => mockInstallInfoStoreHas(...a),
    get: (...a: unknown[]) => mockInstallInfoStoreGet(...a),
    set: jest.fn()
  },
  apiInfoCache: {
    get: jest.fn(),
    set: jest.fn(),
    use_in_memory: jest.fn(),
    commit: jest.fn(),
    discard: jest.fn(),
    clearGeneration: 0
  },
  privateBranchesStore: {
    get: (...a: unknown[]) => mockPrivateBranchesStoreGet(...a)
  },
  configStore: {
    get_nodefault: (...a: unknown[]) => mockConfigStoreGetNodefault(...a),
    set: jest.fn(),
    clear: jest.fn()
  },
  playtimeSyncQueue: {
    has: (...a: unknown[]) => mockPlaytimeHas(...a),
    get: (...a: unknown[]) => mockPlaytimeGet(...a),
    set: (...a: unknown[]) => mockPlaytimeSet(...a),
    delete: (...a: unknown[]) => mockPlaytimeDelete(...a)
  }
}

jest.mock('../redist', () => ({ checkForRedistUpdates: jest.fn() }))
jest.mock('../constants', () => ({
  deriveGogPaths: () => ({
    gogdlConfigPath: '/fake/gog_store/gogdlConfig',
    gogdlAuthConfig: '/fake/gog_store/auth.json'
  })
}))
jest.mock('../games', () => ({ __esModule: true, default: class GOGGame {} }))
jest.mock('i18next', () => ({ languages: ['en'], language: 'en' }))

const mockedAxiosGet = jest.fn()
jest.mock('axios', () => ({
  __esModule: true,
  default: { get: (...a: unknown[]) => mockedAxiosGet(...a) }
}))

import GOGLibraryManager from '../library'
import { collectKnownInstalls } from 'backend/safety/knownInstalls'
import { GOGUser } from '../user'
import {
  getRunnerLogWriter,
  logError,
  logInfo,
  logWarning
} from 'backend/logger'
import { axiosClient } from 'backend/utils'
import CacheStore from 'backend/cache'
import Store from 'backend/store_backend'
import { createTestStoreRoot } from 'backend/testUtils/testStoreRoot'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import type {
  GOGCredentials,
  GogGameInfo,
  GogInstalledInfo,
  GOGImportData,
  GamesDBData,
  Library
} from 'common/types/gog'

const fakeCredentials: GOGCredentials = {
  access_token: 'test-access-token',
  expires_in: 3600,
  token_type: 'bearer',
  scope: 'read',
  session_id: 'session-1',
  refresh_token: 'refresh-1',
  user_id: 'user-1',
  loginType: 1
}

function libraryPage(
  items: Library['items'],
  next_page_token?: string
): { data: Library } {
  return {
    data: { total_count: items.length, limit: 50, items, next_page_token }
  }
}

function makeDeps(): GOGManagerDeps {
  return {
    ...createTestManagerDeps({
      // `mockIsOnline` is read at call time; runOnceWhenOnline never fires (as the old mock).
      onlineMonitor: {
        ...createTestOnlineMonitor(),
        isOnline: () => mockIsOnline(),
        runOnceWhenOnline: jest.fn()
      }
    }),
    stores: { gog: fakeGogStores } as unknown as GOGManagerDeps['stores'],
    commandRunner: {
      callRunner: (...args: unknown[]) => mockCallRunner(...args)
    } as unknown as GOGManagerDeps['commandRunner']
  }
}

describe('debug/gog-spawn-reduction fix 2 -- credentials threaded through getGalaxyLibrary', () => {
  let manager: GOGLibraryManager

  beforeEach(() => {
    manager = new GOGLibraryManager(makeDeps())
    mockIsOnline.mockReturnValue(true)
    mockLibraryStoreGet.mockReturnValue([])
    mockInstalledGamesStoreGet.mockReturnValue([])
  })

  it('getGalaxyLibrary(credentials) never calls GOGUser.getCredentials() -- it uses the credentials passed in', async () => {
    mockedAxiosGet.mockResolvedValueOnce(libraryPage([]))

    // getGalaxyLibrary is private; cast to call it directly, mirroring the
    // class's own internal recursive call shape.
    const result = await (
      manager as unknown as {
        getGalaxyLibrary: (
          credentials: GOGCredentials,
          page_token?: string
        ) => Promise<unknown[]>
      }
    ).getGalaxyLibrary(fakeCredentials)

    expect(result).toEqual([])
    expect(mockGetCredentials).not.toHaveBeenCalled()
    expect(mockedAxiosGet).toHaveBeenCalledWith(
      expect.stringContaining(`/users/${fakeCredentials.user_id}/releases`),
      expect.objectContaining({
        headers: { Authorization: `Bearer ${fakeCredentials.access_token}` }
      })
    )
  })

  it('pagination recursion reuses the SAME credentials across every page -- no re-fetch per page', async () => {
    const pageOneEntry = {
      platform_id: 'gog',
      external_id: '1',
      origin: 'galaxy',
      owned: true,
      date_created: 0,
      owned_since: null,
      certificate: 'cert1'
    }
    const pageTwoEntry = { ...pageOneEntry, external_id: '2' }

    mockedAxiosGet
      .mockResolvedValueOnce(libraryPage([pageOneEntry], 'page-2-token'))
      .mockResolvedValueOnce(libraryPage([pageTwoEntry]))

    const result = await (
      manager as unknown as {
        getGalaxyLibrary: (
          credentials: GOGCredentials,
          page_token?: string
        ) => Promise<unknown[]>
      }
    ).getGalaxyLibrary(fakeCredentials)

    expect(result).toHaveLength(2)
    expect(mockedAxiosGet).toHaveBeenCalledTimes(2)
    // Every page's request used the same passed-in credentials -- proves the
    // recursive call threaded them through rather than re-deriving them.
    for (const call of mockedAxiosGet.mock.calls) {
      expect(call[1]).toEqual(
        expect.objectContaining({
          headers: { Authorization: `Bearer ${fakeCredentials.access_token}` }
        })
      )
    }
    expect(mockedAxiosGet).toHaveBeenNthCalledWith(
      2,
      expect.stringContaining('page_token=page-2-token'),
      expect.anything()
    )
    expect(mockGetCredentials).not.toHaveBeenCalled()
  })

  it('refresh() fetches credentials exactly once and passes them directly into getGalaxyLibrary()', async () => {
    mockIsLoggedIn.mockReturnValue(true)
    mockGetCredentials.mockResolvedValueOnce(fakeCredentials)
    mockLibraryStoreGet.mockReturnValue([])
    mockInstalledGamesStoreGet.mockReturnValue([])

    const getGalaxyLibrarySpy = jest
      .spyOn(
        GOGLibraryManager.prototype as unknown as {
          getGalaxyLibrary: (credentials: GOGCredentials) => Promise<unknown[]>
        },
        'getGalaxyLibrary'
      )
      .mockResolvedValueOnce([])

    await manager.refresh()

    // THE regression this test exists to catch: exactly ONE getCredentials()
    // call per refresh cycle, not two (the previous back-to-back live-log-
    // confirmed defect), and getGalaxyLibrary() receives that SAME object.
    expect(GOGUser.getCredentials).toHaveBeenCalledTimes(1)
    expect(getGalaxyLibrarySpy).toHaveBeenCalledWith(fakeCredentials)

    getGalaxyLibrarySpy.mockRestore()
  })
})

describe('debug/signed-out-installed-games-hidden -- a signed-out refresh still loads the installed overlay', () => {
  let manager: GOGLibraryManager

  beforeEach(() => {
    manager = new GOGLibraryManager(makeDeps())
    mockIsOnline.mockReturnValue(true)
    mockIsLoggedIn.mockReturnValue(false)
    mockInstalledGamesStoreGet.mockReturnValue([
      { appName: 'kept', install_path: '/games/kept' }
    ])
    mockLibraryStoreGet.mockReturnValue([
      { app_name: 'kept', title: 'Kept', is_installed: false, install: {} }
    ])
  })

  it('refresh() while signed out fetches nothing from GOG but reads the installed-games store, so the kept entry reads as installed', async () => {
    await manager.refresh()

    expect(mockGetCredentials).not.toHaveBeenCalled()
    expect(mockInstalledGamesStoreGet).toHaveBeenCalledWith('installed', [])
    expect(manager.getGameInfo('kept')).toEqual(
      expect.objectContaining({
        app_name: 'kept',
        is_installed: true,
        install: expect.objectContaining({ install_path: '/games/kept' })
      })
    )
    expect(manager.getListOfGames()).toEqual([
      expect.objectContaining({ app_name: 'kept', is_installed: true })
    ])
  })
})

describe('debug/gog-spawn-reduction fix 4 -- getInstallInfo() login gate is isLoggedIn(), not getCredentials()', () => {
  let manager: GOGLibraryManager

  beforeEach(() => {
    manager = new GOGLibraryManager(makeDeps())
    mockIsOnline.mockReturnValue(true)
    mockInstallInfoStoreHas.mockReturnValue(false)
    mockInstalledGamesStoreGet.mockReturnValue([])
    mockPrivateBranchesStoreGet.mockReturnValue('')
    mockGetGOGdlBin.mockReturnValue({ dir: '/fake', bin: 'gogdl' })
  })

  it('returns early via isLoggedIn() when not logged in -- never calls GOGUser.getCredentials()', async () => {
    mockIsLoggedIn.mockReturnValue(false)

    const result = await manager.getInstallInfo('123')

    expect(result).toBeUndefined()
    expect(mockIsLoggedIn).toHaveBeenCalled()
    expect(mockGetCredentials).not.toHaveBeenCalled()
    expect(mockCallRunner).not.toHaveBeenCalled()
  })

  it('when logged in, proceeds to the gogdl info CLI call without ever calling GOGUser.getCredentials()', async () => {
    mockIsLoggedIn.mockReturnValue(true)
    mockLibraryStoreGet.mockReturnValue([
      { app_name: '123', title: 'Test Game', install: {} }
    ])
    // Simulate the CLI call aborting so the function returns cleanly right
    // after the credentials-free login gate + the runRunnerCommand call --
    // the size-calculation code below is out of scope for this regression.
    mockCallRunner.mockResolvedValueOnce({
      stdout: '',
      stderr: '',
      abort: true
    })

    const result = await manager.getInstallInfo('123')

    expect(result).toBeUndefined()
    expect(mockIsLoggedIn).toHaveBeenCalled()
    expect(mockGetCredentials).not.toHaveBeenCalled()
    expect(mockCallRunner).toHaveBeenCalledWith(
      expect.arrayContaining(['info', '123']),
      expect.objectContaining({ name: 'gog' }),
      expect.anything()
    )
  })
})

/**
 * ef8597c02 removed a guard that tested the `isOnline` function reference (always
 * truthy, so it never fired); 261112-7wp restores it as a call so offline fetches are
 * blocked while cached install info is still served.
 */
describe('getInstallInfo offline guard (261112-7wp) -- restored as a real isOnline() call', () => {
  let manager: GOGLibraryManager

  beforeEach(() => {
    manager = new GOGLibraryManager(makeDeps())
    mockIsOnline.mockReturnValue(true)
    mockInstallInfoStoreHas.mockReturnValue(false)
    mockInstalledGamesStoreGet.mockReturnValue([])
    mockPrivateBranchesStoreGet.mockReturnValue('')
    mockGetGOGdlBin.mockReturnValue({ dir: '/fake', bin: 'gogdl' })
    mockIsLoggedIn.mockReturnValue(true)
  })

  it('offline with no cache: returns undefined, warns, and makes no gogdl or network call', async () => {
    mockIsOnline.mockReturnValue(false)

    const result = await manager.getInstallInfo('123')

    expect(result).toBeUndefined()
    expect(mockCallRunner).not.toHaveBeenCalled()
    expect(mockedAxiosGet).not.toHaveBeenCalled()
    expect(logWarning).toHaveBeenCalledWith(
      'App offline, unable to get install info',
      expect.anything()
    )
  })

  it('offline with cached install info: still returns the cached value', async () => {
    const cached = { game: { app_name: '123' } }
    mockIsOnline.mockReturnValue(false)
    mockInstallInfoStoreHas.mockReturnValue(true)
    mockInstallInfoStoreGet.mockReturnValue(cached)

    const result = await manager.getInstallInfo('123')

    expect(result).toBe(cached)
    expect(mockCallRunner).not.toHaveBeenCalled()
  })

  it('online: proceeds past the guard to the gogdl info call', async () => {
    mockLibraryStoreGet.mockReturnValue([
      { app_name: '123', title: 'Test Game', install: {} }
    ])
    mockCallRunner.mockResolvedValueOnce({
      stdout: '',
      stderr: '',
      abort: true
    })

    await manager.getInstallInfo('123')

    expect(mockCallRunner).toHaveBeenCalledWith(
      expect.arrayContaining(['info', '123']),
      expect.objectContaining({ name: 'gog' }),
      expect.anything()
    )
  })
})

/**
 * D-35-19-16 regression coverage.
 *
 * `changeGameInstallPath` is reached by two callers with DIFFERENT path contracts:
 * `moveInstall` (`gog/games.ts:794`) passes `moveResult.installPath`, which `moveOnUnix`
 * has already completed to `join(newInstallPath, basename(install_path))`; whereas
 * `changeInstallPath` (`gamedetails/dispatch.ts:230`) passes the raw directory the user
 * picked, which on macOS can only ever be the PARENT because a directory picker cannot
 * select a `.app` bundle. The `osx` branch appended `folder_name` unconditionally, which
 * is right for the second caller and doubled the bundle name for the first -- recording
 * `.../Endless Sky.app/Endless Sky.app`, a path that does not exist, so the moved game
 * could not launch.
 *
 * Tests 1 and 4 fail against the pre-fix source; 2 and 3 pin the behaviour the guard must
 * NOT disturb, so a guard that simply never appends would fail them.
 */
describe('D-35-19-16 -- changeGameInstallPath does not double the macOS bundle name', () => {
  const APP_NAME = '1829678475'
  const FOLDER_NAME = 'Endless Sky.app'

  let manager: GOGLibraryManager
  let installedArray: Array<Record<string, unknown>>

  /** Seed both stores and load the in-memory library the way the app does. */
  async function seedInstalledGame(install_path: string, platform: string) {
    manager = new GOGLibraryManager(makeDeps())
    // Offline so loadLocalLibrary skips checkForOfflineInstallerChanges.
    mockIsOnline.mockReturnValue(false)

    installedArray = [{ appName: APP_NAME, install_path, platform }]
    mockInstalledGamesStoreGet.mockReturnValue(installedArray)
    mockLibraryStoreGet.mockReturnValue([
      {
        app_name: APP_NAME,
        title: 'Endless Sky',
        folder_name: FOLDER_NAME,
        runner: 'gog',
        is_installed: false,
        install: {}
      }
    ])

    manager.refreshInstalled()
    await (
      manager as unknown as { loadLocalLibrary: () => Promise<void> }
    ).loadLocalLibrary()
  }

  const recordedPath = () => manager.getGameInfo(APP_NAME)?.install.install_path

  it('the move caller (already-complete path) records it unchanged', async () => {
    await seedInstalledGame('/Users/u/GameLib/Endless Sky.app', 'osx')

    // What moveOnUnix returns as `installPath`: the destination it actually
    // rsynced to, basename already appended.
    await manager.changeGameInstallPath(
      APP_NAME,
      '/Users/u/Dest/Endless Sky.app'
    )

    expect(recordedPath()).toBe('/Users/u/Dest/Endless Sky.app')
    expect(installedArray[0]?.install_path).toBe(
      '/Users/u/Dest/Endless Sky.app'
    )
  })

  it('the change-install-path caller (parent directory) still gets folder_name appended', async () => {
    await seedInstalledGame('/Users/u/GameLib/Endless Sky.app', 'osx')

    // What the directory picker yields on macOS: the parent, because a `.app`
    // bundle is not selectable as a directory.
    await manager.changeGameInstallPath(APP_NAME, '/Users/u/Dest')

    // The parent and the bundle name are joined with the host's own separator.
    const expected = joinPath('/Users/u/Dest', 'Endless Sky.app')
    expect(recordedPath()).toBe(expected)
    expect(installedArray[0]?.install_path).toBe(expected)
  })

  it('non-osx installs are recorded verbatim, with no append at all', async () => {
    await seedInstalledGame('/games/Endless Sky', 'windows')

    await manager.changeGameInstallPath(APP_NAME, '/games2/Endless Sky')

    expect(recordedPath()).toBe('/games2/Endless Sky')
  })

  it('no recorded path ever contains the bundle name twice', async () => {
    await seedInstalledGame('/Users/u/GameLib/Endless Sky.app', 'osx')

    for (const candidate of [
      '/Users/u/Dest/Endless Sky.app',
      '/Users/u/Dest'
    ]) {
      await manager.changeGameInstallPath(APP_NAME, candidate)
      expect(recordedPath()).not.toContain(`${FOLDER_NAME}/${FOLDER_NAME}`)
    }
  })
})

/**
 * 260907-ppy: `GOGLibraryManager.importGame` used to overwrite an already-installed
 * game's record wholesale, silently dropping fields it does not own. Live evidence:
 * a re-import dropped a previous record's `versionEtag` and `pinnedVersion`,
 * degrading update detection for a game the user never touched.
 *
 * Seeds both `installedGames` (via `refreshInstalled()`) and the private `library`
 * map (via the cast-to-call-private-method pattern already used by the D-35-19-16
 * describe block above) so `importGame`'s `library.get(data.appName)!` has an entry
 * to mutate. Forces `isOnline()` false during seeding so `loadLocalLibrary()` skips
 * `checkForOfflineInstallerChanges` -- unrelated to this behaviour.
 *
 * `getInstallInfo()` is driven through its cache-hit branch (`installInfoStore.has`
 * true) so the test never reaches the login gate or any subprocess call.
 * `createMissingGogdlManifest()` (called unconditionally at the end of `importGame`)
 * is reached, since the real (unmocked) `graceful-fs` `existsSync` legitimately
 * returns `false` for a manifest path that does not exist on this machine -- no
 * spy needed. It then calls `this.runRunnerCommand()`, which is driven through the
 * already-mocked `getGOGdlBin`/`callRunner` (`mockGetGOGdlBin`/`mockCallRunner`,
 * shared with the fix4 describe block above) to return unparseable stdout, which
 * `createMissingGogdlManifest`'s OWN internal try/catch swallows via a mocked
 * `logError` and an early return -- never reaching `getBuilds`/axios.
 */
describe('importGame preserves un-owned InstalledInfo fields on re-import (260907-ppy)', () => {
  const APP_NAME = '1829678475' // Endless Sky
  const FRESH_APP_NAME = '1769415595' // Balrum -- never installed before

  const PREVIOUS_VERSION_ETAG = '688661e1d54090f16fd8742109bc6759'

  let manager: GOGLibraryManager

  const previousRecord: GogInstalledInfo = {
    appName: APP_NAME,
    install_path: '/Users/u/GameLib/Endless Sky.app',
    executable: '/Users/u/GameLib/Endless Sky.app',
    install_size: '100',
    is_dlc: false,
    version: '1.0.0',
    platform: 'osx',
    buildId: 'old-build',
    language: 'en-US',
    installedDLCs: [],
    installedWithDLCs: false,
    versionEtag: PREVIOUS_VERSION_ETAG,
    pinnedVersion: false
  }

  function newImportData(appName: string): GOGImportData {
    return {
      appName,
      buildId: 'new-build',
      title: 'Endless Sky',
      tasks: [],
      installedLanguage: 'fr-FR',
      platform: 'windows',
      versionName: '2.0.0',
      dlcs: ['dlc-1']
    }
  }

  beforeEach(async () => {
    manager = new GOGLibraryManager(makeDeps())

    mockInstallInfoStoreHas.mockReturnValue(true)
    mockInstallInfoStoreGet.mockReturnValue({ manifest: { disk_size: 100 } })
    mockPrivateBranchesStoreGet.mockReturnValue('')
    // Backs createMissingGogdlManifest's runRunnerCommand call, reached because the
    // real graceful-fs existsSync(manifestPath) legitimately returns false here.
    // Unparseable stdout makes createMissingGogdlManifest's OWN try/catch swallow
    // it harmlessly -- see the file-level comment above this describe block.
    mockGetGOGdlBin.mockReturnValue({ dir: '/fake', bin: 'gogdl' })
    mockCallRunner.mockResolvedValue({
      stdout: 'not json',
      stderr: '',
      abort: false
    })

    // Offline so loadLocalLibrary skips checkForOfflineInstallerChanges -- same
    // trick as the D-35-19-16 describe block above.
    mockIsOnline.mockReturnValue(false)
    // `importGame` calls `installedGamesStore.set(...)` then immediately calls
    // `this.refreshInstalled()`, which rebuilds the module-private `installedGames`
    // map from `installedGamesStore.get(...)`. A static mockReturnValue here would
    // make refreshInstalled() wipe out the record importGame just wrote (stale
    // read), which crashes `createMissingGogdlManifest` for a fresh appName (no
    // record at all post-wipe). Back both with a shared in-memory array instead so
    // get() reflects the most recent set().
    let installedStoreBacking: GogInstalledInfo[] = [previousRecord]
    mockInstalledGamesStoreGet.mockImplementation(() => installedStoreBacking)
    mockInstalledGamesStoreSet.mockImplementation(
      (_key: string, value: GogInstalledInfo[]) => {
        installedStoreBacking = value
      }
    )
    mockLibraryStoreGet.mockReturnValue([
      {
        app_name: APP_NAME,
        title: 'Endless Sky',
        runner: 'gog',
        is_installed: false,
        install: {}
      },
      {
        app_name: FRESH_APP_NAME,
        title: 'Balrum',
        runner: 'gog',
        is_installed: false,
        install: {}
      }
    ])

    manager.refreshInstalled()
    await (
      manager as unknown as { loadLocalLibrary: () => Promise<void> }
    ).loadLocalLibrary()
  })

  const installOf = (appName: string) =>
    manager.getGameInfo(appName)?.install as GogInstalledInfo | undefined

  it('re-importing an already-installed game preserves versionEtag and pinnedVersion from the previous record', async () => {
    await manager.importGame(
      newImportData(APP_NAME),
      '/Users/u/Dest/Endless Sky.app'
    )

    expect(installOf(APP_NAME)?.versionEtag).toBe(PREVIOUS_VERSION_ETAG)
    expect(installOf(APP_NAME)?.pinnedVersion).toBe(false)
  })

  it('re-importing still overwrites every import-owned field with the NEW data -- preservation must not become staleness', async () => {
    const newPath = '/Users/u/Dest/Endless Sky.app'
    await manager.importGame(newImportData(APP_NAME), newPath)

    const written = installOf(APP_NAME)
    expect(written?.version).toBe('2.0.0')
    expect(written?.buildId).toBe('new-build')
    expect(written?.platform).toBe('windows')
    expect(written?.install_path).toBe(newPath)
    expect(written?.executable).toBe(newPath)
    expect(written?.installedDLCs).toEqual(['dlc-1'])
  })

  it('a fresh import with no previous record produces a complete InstalledInfo and does not throw', async () => {
    const freshPath = '/Users/u/GameLib/Balrum.app'

    await expect(
      manager.importGame(newImportData(FRESH_APP_NAME), freshPath)
    ).resolves.toBeUndefined()

    const written = installOf(FRESH_APP_NAME)
    expect(written?.appName).toBe(FRESH_APP_NAME)
    expect(written?.install_path).toBe(freshPath)
    expect(written?.versionEtag).toBeUndefined()
  })
})

describe('finding A1 LEG 1 -- syncQueuedPlaytime releases the lock when postPlaytimeSession throws', () => {
  let manager: GOGLibraryManager
  let store: Map<string, unknown>
  const galaxyUserId = 'gid-1'

  beforeEach(() => {
    manager = new GOGLibraryManager(makeDeps())
    // Back the four playtime mocks with a real Map so `has()` reflects true state instead of
    // a canned boolean -- `syncQueuedPlaytime()`'s own `has('lock')` guard and its `set('lock',
    // ...)`/`delete('lock')` calls must all observe the same underlying state for these tests to
    // mean anything.
    store = new Map<string, unknown>()
    mockPlaytimeHas.mockImplementation((key: string) => store.has(key))
    mockPlaytimeGet.mockImplementation((key: string, fallback?: unknown) =>
      store.has(key) ? store.get(key) : fallback
    )
    mockPlaytimeSet.mockImplementation((key: string, value: unknown) => {
      store.set(key, value)
    })
    mockPlaytimeDelete.mockImplementation((key: string) => {
      store.delete(key)
    })
    mockConfigStoreGetNodefault.mockReturnValue({ galaxyUserId })
    // Scope fence 1 (quick-260907-odi): the offline branch at library.ts:188-196 has a separate,
    // out-of-scope double-push defect (missing `continue`). Forcing online here keeps that
    // branch unreached so this suite cannot accidentally depend on its buggy shape.
    mockIsOnline.mockReturnValue(true)
  })

  const sessionA = { appName: 'app-a', session_date: 1, time: 10 }
  const sessionB = { appName: 'app-b', session_date: 2, time: 20 }

  it('releases the lock after postPlaytimeSession rejects -- RED today: the rejection propagates with the lock still set', async () => {
    store.set(galaxyUserId, [sessionA, sessionB])
    jest
      .spyOn(manager, 'postPlaytimeSession')
      .mockRejectedValue(new Error('network error'))

    // The fix wraps the loop in try/finally, not try/catch -- syncQueuedPlaytime() still
    // SETTLES by rejecting (the throw propagates through the `finally`). What must change is
    // that the lock is released before that rejection is observed here, not that the promise
    // stops rejecting.
    await expect(manager.syncQueuedPlaytime()).rejects.toThrow('network error')

    expect(mockPlaytimeHas('lock')).toBe(false)
  })

  it('does not lose queued sessions when postPlaytimeSession rejects -- the queue keeps both original sessions', async () => {
    store.set(galaxyUserId, [sessionA, sessionB])
    jest
      .spyOn(manager, 'postPlaytimeSession')
      .mockRejectedValue(new Error('network error'))

    await expect(manager.syncQueuedPlaytime()).rejects.toThrow('network error')

    expect(mockPlaytimeGet(galaxyUserId, [])).toEqual([sessionA, sessionB])
  })

  it('happy path is unchanged: lock released AND queue overwritten with the (empty) failed array on success', async () => {
    store.set(galaxyUserId, [sessionA, sessionB])
    jest
      .spyOn(manager, 'postPlaytimeSession')
      .mockResolvedValue({ status: 201 } as never)

    await manager.syncQueuedPlaytime()

    expect(mockPlaytimeHas('lock')).toBe(false)
    expect(mockPlaytimeGet(galaxyUserId, [])).toEqual([])
  })
})

describe('getLaunchOptions never yields an undefined option name (IN-02)', () => {
  it('a FileTask without a name and an infoFile without a name yields name: ""', () => {
    const manager = new GOGLibraryManager(makeDeps())
    jest.spyOn(manager, 'readInfoFile').mockReturnValue({
      playTasks: [
        { type: 'FileTask', category: 'game' },
        { type: 'FileTask', category: 'game', name: 'Named' }
      ]
    } as never)

    const options = manager.getLaunchOptions('123')

    expect(options).toHaveLength(2)
    expect(options.map((o) => (o as { name?: string }).name)).toEqual([
      '',
      'Named'
    ])
  })
})

/**
 * debug/gog-offline-empties-cache.md part 2: `refresh()` assembled its result from the fetches
 * that worked and persisted it, so a refresh whose per-game fetches all failed replaced the
 * cached library with just the redistributables entry (and a partial failure dropped each
 * failed game). A failed fetch must never cost the library what it already had.
 */
describe('refresh() keeps the cached library when per-game fetches fail (gog-offline-empties-cache)', () => {
  const galaxyEntry = (id: string) => ({
    platform_id: 'gog',
    external_id: id,
    origin: 'galaxy',
    owned: true,
    date_created: 0,
    owned_since: null,
    certificate: `cert-${id}`
  })
  const cachedGame = (id: string, title: string) => ({
    app_name: id,
    runner: 'gog',
    title,
    install: {},
    is_installed: false
  })
  const cachedOne = cachedGame('1', 'One (cached)')
  const cachedTwo = cachedGame('2', 'Two (cached)')

  let manager: GOGLibraryManager

  /** Runs refresh() through its 5 x 2 s retry waits per failing game without real delays. */
  async function refreshWithFakeTimers() {
    jest.useFakeTimers()
    const done = manager.refresh()
    await jest.runAllTimersAsync()
    return done
  }

  beforeEach(() => {
    manager = new GOGLibraryManager(makeDeps())
    mockIsOnline.mockReturnValue(true)
    mockIsLoggedIn.mockReturnValue(true)
    mockGetCredentials.mockResolvedValue(fakeCredentials)
    mockInstalledGamesStoreGet.mockReturnValue([])
    mockLibraryStoreGet.mockReturnValue([cachedOne, cachedTwo])
    // resetMocks wiped the factory default; refresh() logs the game list through this writer.
    jest
      .mocked(getRunnerLogWriter)
      .mockReturnValue({ logInfo: jest.fn() } as never)
    jest
      .spyOn(
        manager as unknown as {
          getGalaxyLibrary: () => Promise<unknown[]>
        },
        'getGalaxyLibrary'
      )
      .mockResolvedValue([galaxyEntry('1'), galaxyEntry('2')])
  })

  afterEach(() => {
    jest.useRealTimers()
  })

  it('every fetch failing: writes nothing, drops the in-memory cache batch and logs the failure', async () => {
    jest
      .spyOn(manager, 'getGamesdbData')
      .mockRejectedValue(new Error('connection error'))

    await refreshWithFakeTimers()

    expect(fakeGogStores.libraryStore.set).not.toHaveBeenCalled()
    expect(fakeGogStores.apiInfoCache.commit).not.toHaveBeenCalled()
    expect(fakeGogStores.apiInfoCache.discard).toHaveBeenCalledTimes(1)
    expect(logError).toHaveBeenCalledWith(
      expect.stringContaining('keeping the cached library'),
      'Gog'
    )
  })

  it('some fetches failing: a failed game keeps its cached entry and the fetched one is refreshed', async () => {
    jest
      .spyOn(manager, 'getGamesdbData')
      .mockImplementation(async (_store, id) => {
        if (id === '2') return { isUpdated: false, data: {} as never }
        throw new Error('connection error')
      })
    jest.spyOn(manager, 'gogToUnifiedInfo').mockResolvedValue({
      ...cachedGame('2', 'Two (fresh)'),
      canRunOffline: true
    } as never)

    await refreshWithFakeTimers()

    expect(fakeGogStores.libraryStore.set).toHaveBeenCalledTimes(1)
    const [key, written] = fakeGogStores.libraryStore.set.mock.calls[0] as [
      string,
      Array<{ app_name: string; title: string }>
    ]
    expect(key).toBe('games')
    expect(written.map((g) => [g.app_name, g.title])).toEqual([
      ['gog-redist', 'Galaxy Common Redistributables'],
      ['1', 'One (cached)'],
      ['2', 'Two (fresh)']
    ])
    expect(fakeGogStores.apiInfoCache.commit).toHaveBeenCalledTimes(1)
    expect(fakeGogStores.apiInfoCache.discard).not.toHaveBeenCalled()
  })

  it('every fetch succeeding: unchanged, the fetched library is written and committed', async () => {
    jest
      .spyOn(manager, 'getGamesdbData')
      .mockResolvedValue({ isUpdated: false, data: {} as never })
    jest
      .spyOn(manager, 'gogToUnifiedInfo')
      .mockResolvedValue(cachedGame('1', 'One (fresh)') as never)

    await refreshWithFakeTimers()

    expect(fakeGogStores.libraryStore.set).toHaveBeenCalledTimes(1)
    expect(fakeGogStores.apiInfoCache.commit).toHaveBeenCalledTimes(1)
    expect(fakeGogStores.apiInfoCache.discard).not.toHaveBeenCalled()
  })

  it('no gog-platform entries to fetch: nothing failed, so the (empty) library is still written', async () => {
    jest
      .spyOn(
        manager as unknown as {
          getGalaxyLibrary: () => Promise<unknown[]>
        },
        'getGalaxyLibrary'
      )
      .mockResolvedValue([{ ...galaxyEntry('9'), platform_id: 'epic' }])
    const getGamesdbData = jest.spyOn(manager, 'getGamesdbData')

    await refreshWithFakeTimers()

    expect(getGamesdbData).not.toHaveBeenCalled()
    expect(fakeGogStores.libraryStore.set).toHaveBeenCalledTimes(1)
    expect(fakeGogStores.apiInfoCache.commit).toHaveBeenCalledTimes(1)
  })
})

/**
 * .planning/todos/completed/2026-11-25-version-change-clear-races-startup-gog-refresh.md: a cache
 * clear (the version change, Clear Cache, a GOG sign-out) that landed between `use_in_memory()`
 * and `commit()` emptied only the in-memory batch, so the pass wrote an emptied gog_api_info.json
 * next to a full gog_library.json. These cases run the real manager over real CacheStores (the
 * stored files are read back through a second Store on the same root), because the bug lives in
 * how the two interact.
 */
describe('a cache clear during an in-flight refresh (version-change-clear-races-startup-gog-refresh)', () => {
  const galaxyEntry = (id: string) => ({
    platform_id: 'gog',
    external_id: id,
    origin: 'galaxy',
    owned: true,
    date_created: 0,
    owned_since: null,
    certificate: `cert-${id}`
  })
  const unifiedFor = (data: { id?: string | number }) => ({
    app_name: String(data.id),
    runner: 'gog',
    title: `Game ${String(data.id)}`,
    install: {},
    is_installed: false,
    canRunOffline: true
  })
  const GAME_IDS = ['1', '2']

  let rootDir: string
  let manager: GOGLibraryManager
  let apiInfoCache: CacheStore<GamesDBData>
  let libraryStore: CacheStore<GogGameInfo[], 'games'>
  let storedApiInfo: Store
  let storedLibrary: Store
  let gamesdbRequests: string[]

  /** The GOG half of `clearCache` (utils.ts): what a version change, Clear Cache or sign-out runs. */
  function clearGogCaches() {
    apiInfoCache.clear()
    libraryStore.clear()
  }

  const gettingLibraryCount = () =>
    jest
      .mocked(logInfo)
      .mock.calls.filter(([message]) => message === 'Getting GOG library')
      .length

  const storedGameNames = () =>
    (storedLibrary.get('games') as GogGameInfo[] | undefined)?.map(
      (g) => g.app_name
    )

  function seedFromFirstPass(ids: string[]) {
    // What the startup refresh meets after an ordinary launch: gamesdb entries (with an id, so
    // `getGamesdbData` answers from the cache) and the library the previous refresh wrote.
    for (const id of ids) {
      apiInfoCache.set(`gog_${id}`, { id, etag: `old-${id}` } as GamesDBData)
    }
    libraryStore.set(
      'games',
      ids.map((id) => unifiedFor({ id }) as unknown as GogGameInfo)
    )
  }

  function galaxy(ids: string[]) {
    jest
      .spyOn(
        manager as unknown as { getGalaxyLibrary: () => Promise<unknown[]> },
        'getGalaxyLibrary'
      )
      .mockResolvedValue(ids.map(galaxyEntry))
  }

  beforeEach(() => {
    rootDir = mkdtempSync(joinPath(tmpdir(), 'gog-clear-race-'))
    const root = createTestStoreRoot(rootDir)
    apiInfoCache = new CacheStore<GamesDBData>('gog_api_info', undefined, {
      root,
      kind: 'cache'
    })
    libraryStore = new CacheStore<GogGameInfo[], 'games'>('gog_library', null, {
      root,
      kind: 'user-state'
    })
    storedApiInfo = new Store({
      root,
      cwd: 'store_cache',
      name: 'gog_api_info'
    })
    storedLibrary = new Store({ root, cwd: 'store_cache', name: 'gog_library' })

    const baseDeps = makeDeps()
    manager = new GOGLibraryManager({
      ...baseDeps,
      stores: {
        gog: { ...fakeGogStores, apiInfoCache, libraryStore }
      } as unknown as GOGManagerDeps['stores']
    })
    mockIsOnline.mockReturnValue(true)
    mockIsLoggedIn.mockReturnValue(true)
    mockGetCredentials.mockResolvedValue(fakeCredentials)
    mockInstalledGamesStoreGet.mockReturnValue([])
    jest
      .mocked(getRunnerLogWriter)
      .mockReturnValue({ logInfo: jest.fn() } as never)
    gamesdbRequests = []
    jest.mocked(axiosClient.get).mockImplementation((async (url: string) => {
      const id = url.split('/').pop() as string
      gamesdbRequests.push(id)
      return { data: { id }, headers: { etag: `fresh-${id}` } }
    }) as never)
  })

  afterEach(() => {
    rmSync(rootDir, { recursive: true, force: true })
  })

  it('a clear after the last api_info write still leaves gog_api_info and gog_library filled', async () => {
    seedFromFirstPass(GAME_IDS)
    galaxy(GAME_IDS)
    let converted = 0
    jest.spyOn(manager, 'gogToUnifiedInfo').mockImplementation((async (data: {
      id?: string | number
    }) => {
      converted += 1
      // Pass one, second game: every api_info write of the pass is behind it.
      if (converted === 2) clearGogCaches()
      return unifiedFor(data)
    }) as never)

    await manager.refresh()

    expect(storedApiInfo.get('gog_1')).toEqual(
      expect.objectContaining({ id: '1', etag: 'fresh-1' })
    )
    expect(storedApiInfo.get('gog_2')).toEqual(
      expect.objectContaining({ id: '2', etag: 'fresh-2' })
    )
    expect(storedGameNames()).toEqual(['gog-redist', '1', '2'])
    expect(gettingLibraryCount()).toBe(2)
    expect(logInfo).toHaveBeenCalledWith(
      'GOG caches were cleared during the library refresh, refreshing again',
      'Gog'
    )
  })

  it('a clear between games stops the interrupted pass before the remaining fetches', async () => {
    const ids = ['1', '2', '3']
    galaxy(ids)
    let converted = 0
    jest.spyOn(manager, 'gogToUnifiedInfo').mockImplementation((async (data: {
      id?: string | number
    }) => {
      converted += 1
      if (converted === 1) clearGogCaches()
      return unifiedFor(data)
    }) as never)

    await manager.refresh()

    // Pass one asked for game 1 only (it stopped at the top of the next iteration); pass two
    // asked for all three. A pass that fetched on would have asked for 2 and 3 twice.
    expect(gamesdbRequests).toEqual(['1', '1', '2', '3'])
    expect(storedGameNames()).toEqual(['gog-redist', '1', '2', '3'])
    for (const id of ids) {
      expect(storedApiInfo.get(`gog_${id}`)).toEqual(
        expect.objectContaining({ id, etag: `fresh-${id}` })
      )
    }
  })

  it('a sign-out during the refresh writes no library back', async () => {
    seedFromFirstPass(GAME_IDS)
    galaxy(GAME_IDS)
    jest.spyOn(manager, 'gogToUnifiedInfo').mockImplementation((async (data: {
      id?: string | number
    }) => {
      // GOGUser.logout: the signed-out account's caches are cleared.
      clearGogCaches()
      mockIsLoggedIn.mockReturnValue(false)
      return unifiedFor(data)
    }) as never)

    await manager.refresh()

    expect(storedGameNames() ?? []).toEqual([])
    expect(
      Object.keys(storedApiInfo.store).filter((key) => key.startsWith('gog_'))
    ).toEqual([])
    expect(gettingLibraryCount()).toBe(1)
  })

  it('a sign-out that keeps the installed games during the refresh still writes no library back, and the kept entry survives the pass (debug/signed-out-installed-games-hidden)', async () => {
    seedFromFirstPass(GAME_IDS)
    galaxy(GAME_IDS)
    jest.spyOn(manager, 'gogToUnifiedInfo').mockImplementation((async (data: {
      id?: string | number
    }) => {
      // `clearCache(deps, 'gog', { keepInstalled: true })`: read the installed entries, clear (the generation a
      // pass checks moves), then write the installed entries back.
      const kept = libraryStore
        .get('games', [])
        .filter((game) => game.app_name === '1')
      clearGogCaches()
      libraryStore.set('games', kept)
      mockIsLoggedIn.mockReturnValue(false)
      return unifiedFor(data)
    }) as never)

    await manager.refresh()

    // The in-flight pass dropped its batch (the clear moved the generation) and the restarted pass is signed
    // out, so the only library on disk is what the sign-out wrote back.
    expect(storedGameNames()).toEqual(['1'])
    expect(
      Object.keys(storedApiInfo.store).filter((key) => key.startsWith('gog_'))
    ).toEqual([])
    expect(gettingLibraryCount()).toBe(1)
  })

  it('clears on every pass stop after 3 passes, leaving both caches as the clear left them', async () => {
    seedFromFirstPass(GAME_IDS)
    galaxy(GAME_IDS)
    jest.spyOn(manager, 'gogToUnifiedInfo').mockImplementation((async (data: {
      id?: string | number
    }) => {
      clearGogCaches()
      return unifiedFor(data)
    }) as never)

    await manager.refresh()

    expect(gettingLibraryCount()).toBe(3)
    expect(
      jest
        .mocked(logError)
        .mock.calls.filter(([message]) =>
          String(message).includes('each of 3 library refresh passes')
        )
    ).toHaveLength(1)
    expect(storedGameNames() ?? []).toEqual([])
    expect(
      Object.keys(storedApiInfo.store).filter((key) => key.startsWith('gog_'))
    ).toEqual([])
  })

  it('a refresh asked for after the clear joins the post-clear pass instead of racing it', async () => {
    seedFromFirstPass(GAME_IDS)
    galaxy(GAME_IDS)
    let converted = 0
    let joined: Promise<unknown> | undefined
    jest.spyOn(manager, 'gogToUnifiedInfo').mockImplementation((async (data: {
      id?: string | number
    }) => {
      converted += 1
      if (converted === 2) {
        clearGogCaches()
        // A second caller (the sidecar's refreshLibrary handler) arriving mid-pass, not awaited.
        joined = manager.refresh()
      }
      return unifiedFor(data)
    }) as never)

    await manager.refresh()
    await joined

    expect(gettingLibraryCount()).toBe(2)
    for (const id of GAME_IDS) {
      expect(storedApiInfo.get(`gog_${id}`)).toEqual(
        expect.objectContaining({ id, etag: `fresh-${id}` })
      )
    }
    expect(storedGameNames()).toEqual(['gog-redist', '1', '2'])
  })
})

// The persisted entries below are the real shape `refresh()` writes (`is_installed: false`, no
// install path). The guard is driven through the real manager rather than a fake list, because
// the fake lists in uninstallSafety.test.ts and knownInstalls.test.ts hid this (todo
// 2026-11-28-gog-installs-invisible-to-cross-store-removal-guard).
describe('getListOfGames applies the installed.json overlay (261128-r50)', () => {
  let manager: GOGLibraryManager
  let installedEntry: GogGameInfo
  let otherEntry: GogGameInfo

  const record: GogInstalledInfo = {
    appName: '1207658930',
    install_path: '/games/Some Game',
    executable: '/games/Some Game/game.exe',
    install_size: '100',
    is_dlc: false,
    version: '1.0.0',
    platform: 'windows',
    buildId: 'build-1',
    language: 'en-US',
    installedDLCs: [],
    installedWithDLCs: false,
    versionEtag: 'etag-1',
    pinnedVersion: false
  }

  beforeEach(() => {
    manager = new GOGLibraryManager(makeDeps())
    installedEntry = {
      app_name: '1207658930',
      runner: 'gog',
      title: 'Some Game',
      install: {},
      is_installed: false
    } as unknown as GogGameInfo
    otherEntry = {
      app_name: '2',
      runner: 'gog',
      title: 'Other Game',
      install: {},
      is_installed: false
    } as unknown as GogGameInfo
    mockLibraryStoreGet.mockReturnValue([installedEntry, otherEntry])
    mockInstalledGamesStoreGet.mockReturnValue([record])
  })

  it('returns an installed entry with the installed record as its install and leaves the persisted entries untouched', () => {
    manager.refreshInstalled()

    const list = manager.getListOfGames()

    expect(list).toHaveLength(2)
    expect(list[0]?.is_installed).toBe(true)
    expect(list[0]?.install).toEqual(record)
    expect(list[1]).toEqual(otherEntry)
    expect(list[1]?.is_installed).toBe(false)
    expect(installedEntry.is_installed).toBe(false)
    expect(installedEntry.install).toEqual({})
    expect(fakeGogStores.libraryStore.set).not.toHaveBeenCalled()
  })

  it('the cross-store removal guard counts the GOG install as known', () => {
    manager.refreshInstalled()
    const deps = {
      libraryManagers: { gog: manager }
    } as unknown as Parameters<typeof collectKnownInstalls>[0]

    expect(
      collectKnownInstalls(deps, { runner: 'legendary', appName: 'other' })
    ).toEqual([{ key: 'gog:1207658930', path: '/games/Some Game' }])
    expect(
      collectKnownInstalls(deps, { runner: 'gog', appName: '1207658930' })
    ).toEqual([])
  })
})
