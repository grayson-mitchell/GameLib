/**
 * The Epic router pair (Phase 91.2, 91.2-11, D-42 wave G): `LegendaryRouterGame` and `LegendaryRouterLibrary`. Rust is a scripted
 * `requestRustInvoke` answering by channel; the library is a real mirror seeded the way Rust's snapshot seeds it; the cross-store
 * utils the router calls after a Rust op are spied on their own modules (`jest.spyOn`, no module mocks: the backend DI ratchet).
 *
 * Three more checks hold the pair to what it is for: the member-surface guard (every member the rest of the backend calls on the
 * Epic library manager is a router member, so the one construction cast in `storeManagers/index.ts` cannot hide a missing one), and
 * the source-shape check (nothing in either file two members could share).
 */
import type { ManagerDeps } from 'backend/services/types'
import type { GameSettings } from 'common/types'
import {
  RUST_LEGENDARY_CHANGE_INSTALL_PATH,
  RUST_LEGENDARY_EXTRA_INFO,
  RUST_LEGENDARY_FORCE_UNINSTALL,
  RUST_LEGENDARY_GET_INSTALL_INFO,
  RUST_LEGENDARY_IMPORT,
  RUST_LEGENDARY_INSTALL,
  RUST_LEGENDARY_LAUNCH_OPTIONS,
  RUST_LEGENDARY_LIST_UPDATEABLE,
  RUST_LEGENDARY_MOVE_INSTALL,
  RUST_LEGENDARY_REFRESH,
  RUST_LEGENDARY_REFRESH_INSTALLED,
  RUST_LEGENDARY_REPAIR,
  RUST_LEGENDARY_SYNC_SAVES,
  RUST_LEGENDARY_UNINSTALL,
  RUST_LEGENDARY_UPDATE
} from 'common/types/sidecarTransport'
import { legendaryGameInfoFixture } from 'backend/testUtils/gameInfoFixtures'
import { walkStripped, type StrippedFile } from 'backend/testUtils/infoPortGate'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import * as shortcuts from 'backend/humbleshortcuts/shortcuts'
import * as recovery from 'backend/macArch/recovery'
import * as launchRunner from 'backend/launchrust/runner'
import * as launchEngineStep from 'backend/launchEngineStep'
import * as backendUtils from 'backend/utils'
import { createLegendaryRuntime } from '../../legendaryRuntime'
import { LegendaryRouterGame } from '../legendaryRouterGame'
import { LegendaryRouterLibrary } from '../legendaryRouterLibrary'

const APP = 'Fortnite'

interface Call {
  channel: string
  args: unknown[]
}

/** A scripted Rust: each channel answers its script entry (a value, a function of the args, or an Error to reject with). */
function rig(
  answers: Record<string, unknown> = {},
  libraryManagers: Record<string, { getListOfGames: () => unknown[] }> = {}
) {
  const calls: Call[] = []
  const requestRustInvoke = jest.fn(
    (channel: string, args: unknown[]): Promise<unknown> => {
      calls.push({ channel, args })
      const answer = answers[channel]
      if (answer instanceof Error) return Promise.reject(answer)
      return Promise.resolve(
        typeof answer === 'function'
          ? (answer as (a: unknown[]) => unknown)(args)
          : answer
      )
    }
  )
  const legendaryRuntime = createLegendaryRuntime()
  const settings = { wineVersion: { name: 'w' } } as unknown as GameSettings
  const aborts = { create: jest.fn(), delete: jest.fn() }
  const deps = {
    requestRustInvoke,
    legendaryRuntime,
    libraryManagers,
    aborts,
    sendFrontendMessage: jest.fn(),
    gameConfigs: { get: () => ({ config: settings, getSettings: jest.fn() }) }
  } as unknown as ManagerDeps
  const of = (channel: string) => calls.filter((c) => c.channel === channel)
  return {
    deps,
    calls,
    of,
    aborts,
    mirror: legendaryRuntime.mirror,
    game: (appName = APP) => new LegendaryRouterGame(appName, deps),
    library: () => new LegendaryRouterLibrary(deps)
  }
}

/** Seeds the mirror as Rust's boot snapshot does. */
function seed(
  mirror: ReturnType<typeof rig>['mirror'],
  games: ReturnType<typeof legendaryGameInfoFixture>[],
  allGames = games.map((g) => g.app_name)
) {
  mirror.applySnapshot({ rev: 1, games, installed: [], allGames })
}

const run = (over: Record<string, unknown> = {}) => ({
  stdout: '',
  stderr: '',
  ...over
})

let removeShortcuts: jest.SpyInstance
let removeNonSteamGame: jest.SpyInstance
let addShortcuts: jest.SpyInstance
let logError: jest.SpyInstance
let logWarning: jest.SpyInstance

beforeEach(() => {
  jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
  logWarning = jest
    .spyOn(logger, 'logWarning')
    .mockImplementation(() => undefined)
  logError = jest.spyOn(logger, 'logError').mockImplementation(() => undefined)
  removeShortcuts = jest
    .spyOn(shortcuts, 'removeShortcuts')
    .mockResolvedValue(undefined)
  removeNonSteamGame = jest
    .spyOn(shortcuts, 'removeNonSteamGame')
    .mockResolvedValue(undefined)
  addShortcuts = jest
    .spyOn(shortcuts, 'addShortcuts')
    .mockResolvedValue(undefined)
  jest.replaceProperty(environment, 'isMac', false)
  jest.replaceProperty(environment, 'isWindows', false)
})

describe('the tracer: an uninstall and a game-info read', () => {
  test('uninstall sends legendary_uninstall once, then removes the shortcuts and the Steam entry', async () => {
    const r = rig({ [RUST_LEGENDARY_UNINSTALL]: run() })
    seed(r.mirror, [legendaryGameInfoFixture({ app_name: APP })])
    await r.game().uninstall({})
    expect(r.calls).toEqual([
      { channel: RUST_LEGENDARY_UNINSTALL, args: [{ appName: APP }] }
    ])
    expect(removeShortcuts).toHaveBeenCalledTimes(1)
    expect(removeNonSteamGame).toHaveBeenCalledTimes(1)
  })

  test('a title the mirror never held still gets both post-steps', async () => {
    const r = rig({ [RUST_LEGENDARY_UNINSTALL]: run() })
    await r.game('NeverLoaded').uninstall({})
    expect(r.of(RUST_LEGENDARY_UNINSTALL)).toHaveLength(1)
    expect(removeShortcuts).toHaveBeenCalledTimes(1)
    expect(removeNonSteamGame).toHaveBeenCalledTimes(1)
  })

  test('a mirror hit answers the mirror entry; a miss answers the sentinel and logs the existing line once', () => {
    const r = rig()
    const entry = legendaryGameInfoFixture({ app_name: APP, title: 'Hit' })
    seed(r.mirror, [entry])
    expect(r.game().getGameInfo()).toEqual(entry)
    expect(logError).not.toHaveBeenCalled()

    expect(r.game('Missing').getGameInfo()).toEqual({
      app_name: '',
      runner: 'legendary',
      art_cover: '',
      art_square: '',
      install: {},
      is_installed: false,
      title: '',
      canRunOffline: false
    })
    expect(logError).toHaveBeenCalledTimes(1)
    expect(logError.mock.calls[0][0]).toEqual([
      'Could not get game info for',
      'Missing,',
      'returning empty object. Something is probably gonna go wrong soon'
    ])
  })
})

describe('LegendaryRouterGame members', () => {
  test('uninstall keeps the post-steps off for a failed or an aborted run and returns the run', async () => {
    const failed = rig({ [RUST_LEGENDARY_UNINSTALL]: run({ error: 'boom' }) })
    expect(await failed.game().uninstall({})).toMatchObject({ error: 'boom' })
    const aborted = rig({ [RUST_LEGENDARY_UNINSTALL]: run({ abort: true }) })
    expect(await aborted.game().uninstall({})).toMatchObject({ abort: true })
    expect(removeShortcuts).not.toHaveBeenCalled()
    expect(removeNonSteamGame).not.toHaveBeenCalled()
    expect(logError).toHaveBeenCalledTimes(1)
  })

  test('uninstall rejects with what the transport rejected with (no TS fallback)', async () => {
    const r = rig({ [RUST_LEGENDARY_UNINSTALL]: new Error('not-ready') })
    await expect(r.game().uninstall({})).rejects.toThrow('not-ready')
    expect(removeShortcuts).not.toHaveBeenCalled()
  })

  test('forceUninstall sends legendary_force_uninstall and logs a failure instead of rejecting', async () => {
    const r = rig({ [RUST_LEGENDARY_FORCE_UNINSTALL]: null })
    await r.game().forceUninstall()
    expect(r.calls).toEqual([
      { channel: RUST_LEGENDARY_FORCE_UNINSTALL, args: [{ appName: APP }] }
    ])
    const bad = rig({ [RUST_LEGENDARY_FORCE_UNINSTALL]: new Error('x') })
    await expect(bad.game().forceUninstall()).resolves.toBeUndefined()
    expect(logError).toHaveBeenCalledTimes(1)
  })

  test('repair sends legendary_repair and answers the run, logging its error', async () => {
    const r = rig({ [RUST_LEGENDARY_REPAIR]: run({ error: 'nope' }) })
    expect(await r.game().repair()).toMatchObject({ error: 'nope' })
    expect(r.calls).toEqual([
      { channel: RUST_LEGENDARY_REPAIR, args: [{ appName: APP }] }
    ])
    expect(logError).toHaveBeenCalledTimes(1)
  })

  test('importGame sends legendary_import and adds shortcuts only when the import answered no error', async () => {
    const ok = rig({ [RUST_LEGENDARY_IMPORT]: run() })
    await ok.game().importGame('/games/f', 'Windows')
    expect(ok.calls).toEqual([
      {
        channel: RUST_LEGENDARY_IMPORT,
        args: [{ appName: APP, folderPath: '/games/f', platform: 'Windows' }]
      }
    ])
    expect(addShortcuts).toHaveBeenCalledTimes(1)

    addShortcuts.mockClear()
    const failed = rig({
      [RUST_LEGENDARY_IMPORT]: run({ error: 'ERROR: bad' })
    })
    const res = await failed.game().importGame('/games/f', 'Windows')
    expect(res.error).toBe('ERROR: bad')
    expect(addShortcuts).not.toHaveBeenCalled()
  })

  test('moveInstall sends legendary_move_install and maps the status', async () => {
    const r = rig({ [RUST_LEGENDARY_MOVE_INSTALL]: { status: 'done' } })
    expect(await r.game().moveInstall('/new')).toEqual({ status: 'done' })
    expect(r.calls).toEqual([
      {
        channel: RUST_LEGENDARY_MOVE_INSTALL,
        args: [{ appName: APP, newInstallPath: '/new', knownInstalls: [] }]
      }
    ])
    const bad = rig({
      [RUST_LEGENDARY_MOVE_INSTALL]: { status: 'error', error: 'disk' }
    })
    expect(await bad.game().moveInstall('/new')).toEqual({
      status: 'error',
      error: 'disk'
    })
  })

  describe('the move hands Rust every store install but its own (D-48 D)', () => {
    const installed = (app_name: string, install_path: string) => ({
      app_name,
      is_installed: true,
      install: { install_path }
    })
    const managers = () => ({
      legendary: {
        getListOfGames: () => [
          installed(APP, '/Games/Epic/Fortnite'),
          installed('Other', '/Games/Epic/Other')
        ]
      },
      gog: {
        getListOfGames: () => [installed('1207', '/Games/Epic/Fortnite/gog')]
      }
    })

    test('the list is built when the move starts, its own key excluded, and a GOG install inside the old folder is in it', async () => {
      const r = rig(
        { [RUST_LEGENDARY_MOVE_INSTALL]: { status: 'done' } },
        managers()
      )
      await r.game().moveInstall('/new')
      expect(r.calls).toEqual([
        {
          channel: RUST_LEGENDARY_MOVE_INSTALL,
          args: [
            {
              appName: APP,
              newInstallPath: '/new',
              knownInstalls: [
                { key: 'legendary:Other', path: '/Games/Epic/Other' },
                { key: 'gog:1207', path: '/Games/Epic/Fortnite/gog' }
              ]
            }
          ]
        }
      ])
    })

    test('an install another store finishes during the move is not in the list the op was handed', async () => {
      const list = managers()
      const r = rig({ [RUST_LEGENDARY_MOVE_INSTALL]: { status: 'done' } }, list)
      // The op is in flight when the install lands: the request was built from the list at the start.
      const pending = r.game().moveInstall('/new')
      list.gog.getListOfGames = () => [
        installed('1207', '/Games/Epic/Fortnite/gog'),
        installed('late', '/Games/Epic/Fortnite/late')
      ]
      await pending
      const sent = r.calls[0]?.args[0] as { knownInstalls: { key: string }[] }
      expect(sent.knownInstalls.map((k) => k.key)).toEqual([
        'legendary:Other',
        'gog:1207'
      ])
    })

    test('a manager that cannot list sends null, which Rust reads as unknown and refuses the delete', async () => {
      const broken = {
        ...managers(),
        gog: {
          getListOfGames: (): never => {
            throw new Error('no list')
          }
        }
      }
      const r = rig(
        { [RUST_LEGENDARY_MOVE_INSTALL]: { status: 'done' } },
        broken
      )
      await r.game().moveInstall('/new')
      expect(r.calls[0]?.args).toEqual([
        { appName: APP, newInstallPath: '/new', knownInstalls: null }
      ])
    })
  })

  test('syncSaves sends legendary_sync_saves and answers what legendary printed', async () => {
    const r = rig({ [RUST_LEGENDARY_SYNC_SAVES]: 'synced' })
    expect(await r.game().syncSaves('--skip-upload', '/saves')).toBe('synced')
    expect(r.calls).toEqual([
      {
        channel: RUST_LEGENDARY_SYNC_SAVES,
        args: [{ appName: APP, arg: '--skip-upload', path: '/saves' }]
      }
    ])
  })

  test('getExtraInfo sends legendary_extra_info and answers the info', async () => {
    const info = { about: { description: 'd' }, reqs: [], storeUrl: 'u' }
    const r = rig({ [RUST_LEGENDARY_EXTRA_INFO]: info })
    expect(await r.game().getExtraInfo()).toEqual(info)
    expect(r.calls).toEqual([
      { channel: RUST_LEGENDARY_EXTRA_INFO, args: [{ appName: APP }] }
    ])
    const bad = rig({ [RUST_LEGENDARY_EXTRA_INFO]: 'nope' })
    await expect(bad.game().getExtraInfo()).rejects.toThrow()
  })

  test('install sends legendary_install under a registered abort controller and adds shortcuts after a done', async () => {
    const r = rig({ [RUST_LEGENDARY_INSTALL]: { status: 'done' } })
    seed(r.mirror, [legendaryGameInfoFixture({ app_name: APP })])
    const result = await r.game().install({
      path: '/g',
      sdlList: ['hd'],
      platformToInstall: 'Windows'
    } as never)
    expect(result).toEqual({ status: 'done' })
    expect(r.calls).toEqual([
      {
        channel: RUST_LEGENDARY_INSTALL,
        args: [
          {
            appName: APP,
            path: '/g',
            sdlList: ['hd'],
            platformToInstall: 'Windows'
          }
        ]
      }
    ])
    expect(r.aborts.create).toHaveBeenCalledWith(APP)
    expect(r.aborts.delete).toHaveBeenCalledWith(APP)
    expect(addShortcuts).toHaveBeenCalledTimes(1)
  })

  test('install maps abort and error, and adds nothing for a third-party launcher title', async () => {
    const aborted = rig({ [RUST_LEGENDARY_INSTALL]: { status: 'abort' } })
    expect(await aborted.game().install({} as never)).toEqual({
      status: 'abort'
    })
    const failed = rig({
      [RUST_LEGENDARY_INSTALL]: { status: 'error', error: 'no space' }
    })
    expect(await failed.game().install({} as never)).toEqual({
      status: 'error',
      error: 'no space'
    })
    const thirdParty = rig({ [RUST_LEGENDARY_INSTALL]: { status: 'done' } })
    seed(thirdParty.mirror, [
      legendaryGameInfoFixture({ app_name: APP, thirdPartyManagedApp: 'EA' })
    ])
    expect(await thirdParty.game().install({} as never)).toEqual({
      status: 'done'
    })
    expect(addShortcuts).not.toHaveBeenCalled()
  })

  test('a Mac install of a native build makes no arch call and no installed refresh: Rust runs both inside the op, shortcuts stay', async () => {
    jest.replaceProperty(environment, 'isMac', true)
    const check = jest
      .spyOn(recovery, 'checkInstalledMacArch')
      .mockResolvedValue(undefined)
    const r = rig({ [RUST_LEGENDARY_INSTALL]: { status: 'done' } })
    seed(r.mirror, [
      legendaryGameInfoFixture({
        app_name: APP,
        install: { install_path: '/g/f', executable: 'f.app', platform: 'Mac' }
      })
    ])
    expect(
      await r.game().install({ platformToInstall: 'Mac' } as never)
    ).toEqual({ status: 'done' })
    await new Promise((resolve) => setImmediate(resolve))
    expect(check).not.toHaveBeenCalled()
    expect(r.calls.map((c) => c.channel)).toEqual([RUST_LEGENDARY_INSTALL])
    expect(addShortcuts).toHaveBeenCalledTimes(1)
  })

  test('update sends legendary_update and maps its status', async () => {
    const r = rig({ [RUST_LEGENDARY_UPDATE]: { status: 'error' } })
    expect(await r.game().update()).toEqual({ status: 'error' })
    expect(r.calls).toEqual([
      { channel: RUST_LEGENDARY_UPDATE, args: [{ appName: APP }] }
    ])
    const ok = rig({ [RUST_LEGENDARY_UPDATE]: { status: 'done' } })
    expect(await ok.game().update()).toEqual({ status: 'done' })
  })

  test('update forwards abort, so a paused or cancelled update is not read as done (CR-30)', async () => {
    const r = rig({ [RUST_LEGENDARY_UPDATE]: { status: 'abort' } })
    expect(await r.game().update()).toEqual({ status: 'abort' })
    expect(r.aborts.create).toHaveBeenCalledWith(APP)
    expect(r.aborts.delete).toHaveBeenCalledWith(APP)
  })

  test('launch logs one warning and answers false', async () => {
    const r = rig()
    expect(await r.game().launch(undefined as never)).toBe(false)
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(r.calls).toEqual([])
  })

  test('onInstallOrUpdateOutput logs a warning', () => {
    rig().game().onInstallOrUpdateOutput('installing', 'x', 1)
    expect(logWarning).toHaveBeenCalledTimes(1)
  })

  test('isNative: a Windows host is true; macOS with a Mac install is true; macOS with a Windows install is false', () => {
    const entry = (platform: string) =>
      legendaryGameInfoFixture({
        app_name: APP,
        install: { platform } as never
      })

    jest.replaceProperty(environment, 'isWindows', true)
    const win = rig()
    seed(win.mirror, [entry('Windows')])
    expect(win.game().isNative()).toBe(true)

    jest.replaceProperty(environment, 'isWindows', false)
    jest.replaceProperty(environment, 'isMac', true)
    const mac = rig()
    seed(mac.mirror, [entry('Mac')])
    expect(mac.game().isNative()).toBe(true)
    const crossover = rig()
    seed(crossover.mirror, [entry('Windows')])
    expect(crossover.game().isNative()).toBe(false)
  })

  test('isGameAvailable reads the mirror entry and the install folder', async () => {
    const r = rig()
    seed(r.mirror, [
      legendaryGameInfoFixture({
        app_name: APP,
        is_installed: true,
        install: { install_path: __dirname }
      }),
      legendaryGameInfoFixture({
        app_name: 'Gone',
        is_installed: true,
        install: { install_path: '/definitely/not/here' }
      }),
      legendaryGameInfoFixture({ app_name: 'Not', is_installed: false })
    ])
    expect(await r.game().isGameAvailable()).toBe(true)
    expect(await r.game('Gone').isGameAvailable()).toBe(false)
    expect(await r.game('Not').isGameAvailable()).toBe(false)
    expect(await r.game('Unknown').isGameAvailable()).toBe(false)
  })

  test('stop ends the tracked run and shuts Wine down for a title that is not native', async () => {
    const kill = jest.spyOn(launchRunner, 'trackedKill').mockResolvedValue(null)
    jest
      .spyOn(launchEngineStep, 'launchSettingsFor')
      .mockResolvedValue({} as never)
    const shutdown = jest
      .spyOn(backendUtils, 'shutdownWine')
      .mockResolvedValue(undefined as never)
    const r = rig()
    seed(r.mirror, [legendaryGameInfoFixture({ app_name: APP })])
    await r.game().stop()
    expect(kill).toHaveBeenCalledWith(expect.anything(), {
      runner: 'legendary',
      key: APP
    })
    expect(shutdown).toHaveBeenCalledTimes(1)
    shutdown.mockClear()
    await r.game().stop(false)
    expect(shutdown).not.toHaveBeenCalled()
  })

  test('getSettings answers the per-game config', async () => {
    const r = rig()
    expect(await r.game().getSettings()).toEqual({ wineVersion: { name: 'w' } })
  })
})

describe('LegendaryRouterLibrary members', () => {
  test('getGame answers a LegendaryRouterGame for the app', () => {
    const game = rig().library().getGame(APP)
    expect(game).toBeInstanceOf(LegendaryRouterGame)
    expect(game.appName).toBe(APP)
  })

  test('init is a no-op and sends nothing to Rust', async () => {
    const r = rig()
    await r.library().init()
    expect(r.calls).toEqual([])
  })

  test('getGameInfo, getListOfGames and hasGame read the mirror', () => {
    const r = rig()
    const a = legendaryGameInfoFixture({ app_name: 'A' })
    const b = legendaryGameInfoFixture({ app_name: 'B' })
    seed(r.mirror, [a, b], ['A', 'B', 'C'])
    const library = r.library()
    expect(library.getGameInfo('A')).toEqual(a)
    expect(library.getGameInfo('Z')).toBeUndefined()
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(library.getListOfGames()).toEqual([a, b])
    expect(library.hasGame('C')).toBe(true)
    expect(library.hasGame('Z')).toBe(false)
    expect(r.calls).toEqual([])
  })

  test('refresh sends legendary_refresh and answers the empty run result', async () => {
    const r = rig({ [RUST_LEGENDARY_REFRESH]: run() })
    expect(await r.library().refresh()).toEqual(run())
    expect(r.calls).toEqual([{ channel: RUST_LEGENDARY_REFRESH, args: [] }])
  })

  test('refreshInstalled sends legendary_refresh_installed and rejects when Rust does', async () => {
    const r = rig({ [RUST_LEGENDARY_REFRESH_INSTALLED]: null })
    await r.library().refreshInstalled()
    expect(r.calls).toEqual([
      { channel: RUST_LEGENDARY_REFRESH_INSTALLED, args: [] }
    ])
    const bad = rig({ [RUST_LEGENDARY_REFRESH_INSTALLED]: new Error('x') })
    await expect(bad.library().refreshInstalled()).rejects.toThrow('x')
  })

  test('getInstallInfo, listUpdateableGames, getLaunchOptions and changeGameInstallPath send their channels', async () => {
    const info = { manifest: {}, game: {} }
    const r = rig({
      [RUST_LEGENDARY_GET_INSTALL_INFO]: info,
      [RUST_LEGENDARY_LIST_UPDATEABLE]: ['A'],
      [RUST_LEGENDARY_LAUNCH_OPTIONS]: [{ type: 'basic', name: 'n' }],
      [RUST_LEGENDARY_CHANGE_INSTALL_PATH]: null
    })
    const library = r.library()
    expect(await library.getInstallInfo(APP, 'Windows')).toBe(info)
    expect(await library.listUpdateableGames()).toEqual(['A'])
    expect(await library.getLaunchOptions(APP)).toEqual([
      { type: 'basic', name: 'n' }
    ])
    await library.changeGameInstallPath(APP, '/new/Fortnite')
    expect(r.calls).toEqual([
      {
        channel: RUST_LEGENDARY_GET_INSTALL_INFO,
        args: [{ appName: APP, installPlatform: 'Windows' }]
      },
      { channel: RUST_LEGENDARY_LIST_UPDATEABLE, args: [] },
      { channel: RUST_LEGENDARY_LAUNCH_OPTIONS, args: [{ appName: APP }] },
      {
        channel: RUST_LEGENDARY_CHANGE_INSTALL_PATH,
        args: [{ appName: APP, newPath: '/new/Fortnite' }]
      }
    ])
  })

  test('changeVersionPinnedStatus warns and installState does nothing', () => {
    const r = rig()
    r.library().changeVersionPinnedStatus(APP, true)
    r.library().installState(APP, false)
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(r.calls).toEqual([])
  })
})

// ---- the member-surface guard --------------------------------------------------------------------------------------------

const MEMBER_CALL =
  /(?:\blibrary|\blibraryManagers|\bmanagers\.library)(?:\.legendary|\[\s*['"]legendary['"]\s*\])\s*\??\.\s*([A-Za-z_$][\w$]*)/g

/** `file#member` for every member of the Epic library manager any file under `src/backend` calls that the router class lacks (the old island, and the exclusion list that skipped it, are gone, 91.2-14). */
function missingMembers(files: readonly StrippedFile[]): string[] {
  const served = new Set(
    Object.getOwnPropertyNames(LegendaryRouterLibrary.prototype)
  )
  const missing = new Set<string>()
  for (const f of files) {
    for (const m of f.code.matchAll(MEMBER_CALL)) {
      const member = m[1] ?? ''
      if (!served.has(member)) missing.add(`${f.path}#${member}`)
    }
  }
  return [...missing].sort()
}

const backendWalk = walkStripped(['src/backend'], { ext: /\.tsx?$/ })
// 97.3-14: 400 -> 390; the DRM / overlay / bridge-runtime closure left 393 scanned files (anti-vacuity only).
// 97.3-16: 390 -> 389 (engineSync.ts, selectionView.ts, offlineRefusal.ts and their tests deleted; measured 389).
// 97.3-19: 389 -> 386 (three files deleted after 97.3-16; measured 386, anti-vacuity only).
const FILES_FLOOR = 386

describe('member-surface guard (T-91.2-24)', () => {
  test('anti-vacuity: the walk read a real src/backend tree', () => {
    assertAtOrAboveFloor(
      'legendaryRouter member-surface files',
      backendWalk.count,
      FILES_FLOOR
    )
  })

  test('every member any `src/backend` file calls on the Epic library manager is a router member', () => {
    expect(missingMembers(backendWalk.files)).toEqual([])
  })

  test('the detector sees a planted call to a member the router lacks, in both spellings', () => {
    const plant = (path: string, code: string): StrippedFile => ({
      path,
      raw: code,
      code
    })
    expect(
      missingMembers([
        plant(
          'src/backend/planted.ts',
          "deps.managers.library.legendary.runRunnerCommand({})\ndeps.libraryManagers['legendary'].commandToArgsArray(x)\nlibraryManagers.legendary.getGameInfo('a')"
        )
      ])
    ).toEqual([
      'src/backend/planted.ts#commandToArgsArray',
      'src/backend/planted.ts#runRunnerCommand'
    ])
    // No path is exempt any more: a call from where the old island lived is reported like any other.
    expect(
      missingMembers([
        plant(
          'src/backend/storeManagers/legendary/games.ts',
          'this.deps.libraryManagers.legendary.runRunnerCommand({})'
        )
      ])
    ).toEqual(['src/backend/storeManagers/legendary/games.ts#runRunnerCommand'])
  })
})

// ---- the source shape -----------------------------------------------------------------------------------------------------

describe('source shape (the router holds no state, so two members on one title share nothing)', () => {
  const routerFiles = walkStripped(
    ['src/backend/storeManagers/legendary/router'],
    { ext: /\.ts$/ }
  ).files

  test('anti-vacuity: both router files were scanned', () => {
    expect(routerFiles.map((f) => f.path).sort()).toEqual([
      'src/backend/storeManagers/legendary/router/legendaryRouterGame.ts',
      'src/backend/storeManagers/legendary/router/legendaryRouterLibrary.ts'
    ])
  })

  test('neither file has a module-level let, setTimeout, setInterval or new Map(', () => {
    for (const f of routerFiles) {
      expect({ file: f.path, hit: /^let\s/m.test(f.code) }).toEqual({
        file: f.path,
        hit: false
      })
      expect(f.code).not.toMatch(/\bsetTimeout\b/)
      expect(f.code).not.toMatch(/\bsetInterval\b/)
      expect(f.code).not.toMatch(/new Map\(/)
    }
  })

  test('neither file imports the old island', () => {
    for (const f of routerFiles) {
      expect(f.code).not.toMatch(
        /legendary\/(games|library|user|setup|eos_overlay|commands)['/]/
      )
    }
  })

  test('the source-shape detector sees a planted module-level let and a Map', () => {
    expect(/^let\s/m.test('const a = 1\nlet cache\n')).toBe(true)
    expect(/new Map\(/.test('const m = new Map()')).toBe(true)
  })
})
