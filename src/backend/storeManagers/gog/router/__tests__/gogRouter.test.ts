/**
 * The GOG router pair (Phase 92.1, 92.1-07, D-21, D-12): `GogRouterGame` and `GogRouterLibrary`. Rust is a scripted
 * `requestRustInvoke` answering by channel; the library is a real mirror seeded the way Rust's snapshot seeds it; the cross-store
 * utils the router calls after a Rust op are spied on their own modules (`jest.spyOn`, no module mocks: the backend DI ratchet).
 *
 * The facade replay holds the router to what the TypeScript manager answered: every case of `golden/facade/` (recorded from the TS
 * by `facade.oracle.test.ts` before it is deleted) is replayed over a mirror seeded from the case's own library, and the compared
 * count is printed against the MANIFEST floor.
 *
 * Three more checks hold the pair to what it is for: the member tests (one shim call per member and the TS post-steps it owes),
 * the member-surface guard (every member the rest of the backend calls on the GOG library manager is a router member, bar the
 * rows a later 92.1 plan removes), and the source-shape check (nothing in either file two members could share).
 */
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'
import type { ManagerDeps } from 'backend/services/types'
import type { GameSettings } from 'common/types'
import type { GogGameInfo, GogInstalledInfo } from 'common/types/gog'
import {
  RUST_GOG_APPLY_MAC_ARCH,
  RUST_GOG_CHANGE_PINNED_STATUS,
  RUST_GOG_CHECK_OFFLINE_INSTALLER,
  RUST_GOG_EXECUTABLE,
  RUST_GOG_EXTRA_INFO,
  RUST_GOG_FORCE_UNINSTALL,
  RUST_GOG_IMPORT,
  RUST_GOG_INSTALL,
  RUST_GOG_INSTALL_INFO,
  RUST_GOG_LAUNCH_OPTIONS,
  RUST_GOG_LIST_UPDATEABLE,
  RUST_GOG_MOVE_INSTALL,
  RUST_GOG_PLAYTIME_GET,
  RUST_GOG_PRODUCT_API,
  RUST_GOG_REFRESH,
  RUST_GOG_REFRESH_INSTALLED,
  RUST_GOG_REPAIR,
  RUST_GOG_SYNC_SAVES,
  RUST_GOG_UNINSTALL,
  RUST_GOG_UPDATE,
  RUST_GOG_ACHIEVEMENTS
} from 'common/types/sidecarTransport'
import { walkStripped, type StrippedFile } from 'backend/testUtils/infoPortGate'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import * as shortcuts from 'backend/humbleshortcuts/shortcuts'
import * as recovery from 'backend/macArch/recovery'
import * as launchRunner from 'backend/launchrust/runner'
import * as launchEngineStep from 'backend/launchEngineStep'
import * as backendUtils from 'backend/utils'
import * as refusal from 'backend/safety/refusal'
import { createGogRuntime } from '../../gogRuntime'
import type { GogMirrorGame } from '../../mirror/GogLibraryMirror'
import { GogRouterGame } from '../gogRouterGame'
import { GogRouterLibrary } from '../gogRouterLibrary'

const APP = '1207658930'

interface Call {
  channel: string
  args: unknown[]
}

interface Managers {
  [runner: string]: {
    getListOfGames: () => unknown[]
    getGame?: (id: string) => { getGameInfo: () => { title: string } }
  }
}

/** A scripted Rust: each channel answers its script entry (a value, a function of the args, or an Error to reject with). */
function rig(
  answers: Record<string, unknown> = {},
  libraryManagers: Managers = {},
  queued: Array<{ params: { appName: string } }> = []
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
  const gogRuntime = createGogRuntime({ clock: {} as never })
  const settings = { wineVersion: { name: 'w' } } as unknown as GameSettings
  const aborts = { create: jest.fn(), delete: jest.fn() }
  const addToQueue = jest.fn(() => Promise.resolve())
  const sendFrontendMessage = jest.fn()
  const deps = {
    requestRustInvoke,
    gogRuntime,
    libraryManagers,
    aborts,
    sendFrontendMessage,
    gameConfigs: { get: () => ({ config: settings, getSettings: jest.fn() }) },
    paths: { userHome: '/home/u', appFolder: '/home/u/gamelib' },
    config: { getSettings: () => ({ defaultInstallPath: '/games' }) },
    getDownloadQueue: () => ({
      getQueueInformation: () => ({ elements: queued }),
      addToQueue
    })
  } as unknown as ManagerDeps
  const of = (channel: string) => calls.filter((c) => c.channel === channel)
  return {
    deps,
    calls,
    of,
    aborts,
    addToQueue,
    sendFrontendMessage,
    mirror: gogRuntime.mirror,
    game: (appName: string = APP) => new GogRouterGame(appName, deps),
    library: () => new GogRouterLibrary(deps)
  }
}

type Rig = ReturnType<typeof rig>

/** Seeds the mirror as Rust's boot snapshot does. */
function seed(
  mirror: Rig['mirror'],
  games: GogGameInfo[],
  installed: GogInstalledInfo[] = []
) {
  mirror.applySnapshot({
    rev: 1,
    games: games as GogMirrorGame[],
    installed: installed.map((info) => ({
      appName: info.appName ?? '',
      info
    })),
    missingInstallFolders: []
  })
}

const entry = (over: Partial<GogGameInfo> = {}): GogGameInfo => ({
  runner: 'gog',
  app_name: APP,
  title: 'The Witcher',
  art_cover: 'https://cdn.example/cover.jpg',
  art_square: 'https://cdn.example/square.jpg',
  install: {},
  is_installed: false,
  canRunOffline: true,
  ...over
})

const run = (over: Record<string, unknown> = {}) => ({
  stdout: '',
  stderr: '',
  ...over
})

let logError: jest.SpyInstance
let logWarning: jest.SpyInstance
let logInfo: jest.SpyInstance
let removeShortcuts: jest.SpyInstance
let removeNonSteamGame: jest.SpyInstance
let addShortcuts: jest.SpyInstance
let pushRefusal: jest.SpyInstance

beforeEach(() => {
  logInfo = jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)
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
  pushRefusal = jest
    .spyOn(refusal, 'pushRemovalRefusal')
    .mockImplementation(() => undefined)
  jest.replaceProperty(environment, 'isMac', false)
  jest.replaceProperty(environment, 'isWindows', false)
  jest.replaceProperty(environment, 'isLinux', false)
})

// ---- the facade replay ---------------------------------------------------------------------------------------------------

const FACADE_DIR = join(
  __dirname,
  '..',
  '..',
  '..',
  '..',
  '..',
  '..',
  'src-tauri',
  'crates',
  'gamelib-gog',
  'tests',
  'fixtures',
  'golden',
  'facade'
)

interface FacadeGolden {
  case: string
  platform: 'darwin' | 'linux' | 'win32'
  call: { target: 'library' | 'game'; member: string; args: string[] }
  seed: { library: GogGameInfo[]; installed: GogInstalledInfo[] }
  result: unknown
  logs: Array<{
    level: 'info' | 'warning' | 'error'
    prefix: unknown
    text: unknown
  }>
}

function readFacade(): { cases: FacadeGolden[]; floor: number } {
  const manifest = JSON.parse(
    readFileSync(join(FACADE_DIR, 'MANIFEST.json'), 'utf8')
  ) as { count: number; floor: number }
  const cases = readdirSync(FACADE_DIR)
    .filter(
      (n) => n.endsWith('.json') && n !== 'MANIFEST.json' && n !== 'deltas.json'
    )
    .sort()
    .map(
      (n) =>
        JSON.parse(readFileSync(join(FACADE_DIR, n), 'utf8')) as FacadeGolden
    )
  return { cases, floor: manifest.floor }
}

/** The mirror's library as Rust frames it: every entry with the install overlay laid over it. */
function overlaid(library: GogGameInfo[], installed: GogInstalledInfo[]) {
  return library.map((game) => {
    const record = installed.find((i) => i.appName === game.app_name)
    return record ? { ...game, is_installed: true, install: record } : game
  })
}

function replay(c: FacadeGolden): { result: unknown; logs: unknown[] } {
  const r = rig()
  seed(r.mirror, overlaid(c.seed.library, c.seed.installed), c.seed.installed)
  jest.replaceProperty(environment, 'isMac', c.platform === 'darwin')
  jest.replaceProperty(environment, 'isLinux', c.platform === 'linux')
  jest.replaceProperty(environment, 'isWindows', c.platform === 'win32')
  logInfo.mockClear()
  logWarning.mockClear()
  logError.mockClear()
  const [first] = c.call.args
  let result: unknown
  if (c.call.target === 'library') {
    result =
      c.call.member === 'getListOfGames'
        ? r.library().getListOfGames()
        : r.library().getGameInfo(first ?? '')
  } else {
    const game = r.library().getGame(first ?? '')
    result = c.call.member === 'isNative' ? game.isNative() : game.getGameInfo()
  }
  const logs = [
    ...logInfo.mock.calls.map(([text, prefix]) => ({
      level: 'info',
      prefix,
      text
    })),
    ...logWarning.mock.calls.map(([text, prefix]) => ({
      level: 'warning',
      prefix,
      text
    })),
    ...logError.mock.calls.map(([text, prefix]) => ({
      level: 'error',
      prefix,
      text
    }))
  ]
  expect(r.calls).toEqual([])
  return { result: JSON.parse(JSON.stringify(result ?? null)) as unknown, logs }
}

describe('the tracer: the router answers what the TS manager recorded (golden/facade)', () => {
  const facade = readFacade()

  test('anti-vacuity: the facade golden is read at or above the MANIFEST floor', () => {
    assertAtOrAboveFloor(
      'gogRouter facade cases',
      facade.cases.length,
      facade.floor
    )
  })

  test.each(facade.cases.map((c) => [c.case, c] as const))('%s', (_id, c) => {
    const { result, logs } = replay(c)
    expect(result).toEqual(c.result)
    expect(logs).toEqual(c.logs)
  })

  test('a mirror hit answers the mirror entry; a miss answers the sentinel and logs the existing line once', () => {
    const r = rig()
    const hit = facade.cases[0]?.seed.library[0]
    expect(hit).toBeDefined()
    seed(r.mirror, hit ? [hit] : [])
    expect(r.game(hit?.app_name ?? '').getGameInfo()).toEqual(hit)
    expect(logError).not.toHaveBeenCalled()
    expect(r.game('Missing').getGameInfo().app_name).toBe('')
    expect(logError).toHaveBeenCalledTimes(1)
  })

  test('prints the compared count against the floor', () => {
    let compared = 0
    for (const c of facade.cases) {
      const { result, logs } = replay(c)
      expect({ result, logs }).toEqual({ result: c.result, logs: c.logs })
      compared++
    }
    assertAtOrAboveFloor('gogRouter facade compared', compared, facade.floor)
    process.stdout.write(
      `facade golden: compared ${compared} floor ${facade.floor}\n`
    )
  })
})

// ---- the Game members ----------------------------------------------------------------------------------------------------

describe('GogRouterGame: uninstall and move hand Rust the removal census (92-23, T-92.1-16)', () => {
  const installed = (app_name: string, install_path: string) => ({
    app_name,
    is_installed: true,
    install: { install_path }
  })
  const managers = (): Managers => ({
    legendary: {
      getListOfGames: () => [installed('Other', '/Games/Epic/Other')],
      getGame: () => ({ getGameInfo: () => ({ title: 'Other Epic' }) })
    },
    gog: {
      getListOfGames: () => [
        installed(APP, '/Games/GOG/Self'),
        installed('1207', '/Games/GOG/Sibling')
      ],
      getGame: () => ({ getGameInfo: () => ({ title: 'Sibling' }) })
    }
  })
  const removal = {
    knownInstalls: [
      { key: 'legendary:Other', path: '/Games/Epic/Other' },
      { key: 'gog:1207', path: '/Games/GOG/Sibling' }
    ],
    protectedRoots: expect.arrayContaining(['/home/u', '/games']) as unknown,
    knownTitles: { 'legendary:Other': 'Other Epic', 'gog:1207': 'Sibling' }
  }

  test('uninstall sends gog_uninstall once with the census, then removes the shortcuts and the Steam entry', async () => {
    const r = rig({ [RUST_GOG_UNINSTALL]: run() }, managers())
    await r.game().uninstall({ shouldRemovePrefix: true })
    expect(r.calls).toEqual([
      {
        channel: RUST_GOG_UNINSTALL,
        args: [APP, { shouldRemovePrefix: true }, removal]
      }
    ])
    expect(removeShortcuts).toHaveBeenCalledTimes(1)
    expect(removeNonSteamGame).toHaveBeenCalledTimes(1)
  })

  test('an unset shouldRemovePrefix sends an empty options object, not an undefined member', async () => {
    const r = rig({ [RUST_GOG_UNINSTALL]: run() }, managers())
    await r.game().uninstall({})
    expect(r.calls[0]?.args[1]).toEqual({})
  })

  test.each([['refused'], ['failed']])(
    'a %s answer runs neither post-step and sends no second notice',
    async (flag) => {
      const r = rig(
        { [RUST_GOG_UNINSTALL]: run({ [flag]: true, stderr: 'a-reason' }) },
        managers()
      )
      const answer = await r.game().uninstall({})
      expect(answer).toEqual({
        stdout: '',
        stderr: 'a-reason',
        [flag]: true
      })
      expect(removeShortcuts).not.toHaveBeenCalled()
      expect(removeNonSteamGame).not.toHaveBeenCalled()
      expect(pushRefusal).not.toHaveBeenCalled()
      expect(r.sendFrontendMessage).not.toHaveBeenCalled()
    }
  )

  test('a store that cannot list sends knownInstalls null (Rust refuses on it) and no titles', async () => {
    const broken: Managers = {
      ...managers(),
      legendary: {
        getListOfGames: (): never => {
          throw new Error('no list')
        }
      }
    }
    const r = rig({ [RUST_GOG_UNINSTALL]: run() }, broken)
    await r.game().uninstall({})
    expect(r.calls[0]?.args[2]).toEqual({
      knownInstalls: null,
      protectedRoots: expect.any(Array) as unknown
    })
  })

  test('uninstall rejects with what the transport rejected with (no TS fallback)', async () => {
    const r = rig(
      { [RUST_GOG_UNINSTALL]: new Error('gog_uninstall:failed') },
      managers()
    )
    await expect(r.game().uninstall({})).rejects.toThrow('gog_uninstall:failed')
    expect(removeShortcuts).not.toHaveBeenCalled()
  })

  test('moveInstall sends the census and maps the status', async () => {
    const r = rig({ [RUST_GOG_MOVE_INSTALL]: { status: 'done' } }, managers())
    expect(await r.game().moveInstall('/new')).toEqual({ status: 'done' })
    expect(r.calls).toEqual([
      { channel: RUST_GOG_MOVE_INSTALL, args: [APP, '/new', removal] }
    ])
    const bad = rig(
      { [RUST_GOG_MOVE_INSTALL]: { status: 'error', error: 'nope' } },
      managers()
    )
    expect(await bad.game().moveInstall('/new')).toEqual({
      status: 'error',
      error: 'nope'
    })
  })

  test('the list is built when the call starts, so an install finished during the move is not in it', async () => {
    const list = managers()
    const r = rig({ [RUST_GOG_MOVE_INSTALL]: { status: 'done' } }, list)
    const pending = r.game().moveInstall('/new')
    list.legendary = {
      getListOfGames: () => [installed('late', '/Games/Epic/late')]
    }
    await pending
    const sent = r.calls[0]?.args[2] as { knownInstalls: { key: string }[] }
    expect(sent.knownInstalls.map((k) => k.key)).toEqual([
      'legendary:Other',
      'gog:1207'
    ])
  })
})

describe('GogRouterGame members', () => {
  test('install sends gog_install under a registered abort controller and adds shortcuts after a done', async () => {
    const r = rig({ [RUST_GOG_INSTALL]: { status: 'done' } })
    seed(r.mirror, [entry({ folder_name: 'The_Witcher' })])
    const out = await r.game().install({
      path: '/games',
      platformToInstall: 'Windows',
      installDlcs: ['d1'],
      installLanguage: 'en-US',
      sdlList: ['x'],
      dependencies: ['y']
    })
    expect(out).toEqual({ status: 'done' })
    // The strict decode takes no `sdlList` or `dependencies`, and an unset member is left out.
    expect(r.calls).toEqual([
      {
        channel: RUST_GOG_INSTALL,
        args: [
          {
            appName: APP,
            path: '/games',
            platformToInstall: 'Windows',
            installDlcs: ['d1'],
            installLanguage: 'en-US'
          }
        ]
      }
    ])
    expect(r.aborts.create).toHaveBeenCalledWith(APP)
    expect(r.aborts.delete).toHaveBeenCalledWith(APP)
    await new Promise((resolve) => setImmediate(resolve))
    expect(addShortcuts).toHaveBeenCalledTimes(1)
  })

  test('install maps abort and error, and runs neither post-step for them', async () => {
    const check = jest
      .spyOn(recovery, 'checkInstalledMacArch')
      .mockResolvedValue(undefined)
    jest.replaceProperty(environment, 'isMac', true)
    const abort = rig({ [RUST_GOG_INSTALL]: { status: 'abort' } })
    expect(
      await abort.game().install({ path: '/g', platformToInstall: 'Mac' })
    ).toEqual({ status: 'abort' })
    const bad = rig({ [RUST_GOG_INSTALL]: { status: 'error', error: 'e' } })
    expect(
      await bad.game().install({ path: '/g', platformToInstall: 'Mac' })
    ).toEqual({ status: 'error', error: 'e' })
    await new Promise((resolve) => setImmediate(resolve))
    expect(addShortcuts).not.toHaveBeenCalled()
    expect(check).not.toHaveBeenCalled()
    expect(abort.aborts.delete).toHaveBeenCalledTimes(1)
  })

  test('a Mac install of a native build runs the arch check with gogApplyMacArch as its apply', async () => {
    jest.replaceProperty(environment, 'isMac', true)
    const check = jest
      .spyOn(recovery, 'checkInstalledMacArch')
      .mockResolvedValue(undefined)
    const r = rig({
      [RUST_GOG_INSTALL]: { status: 'done' },
      [RUST_GOG_APPLY_MAC_ARCH]: null
    })
    seed(
      r.mirror,
      [entry({ folder_name: 'The_Witcher' })],
      [
        {
          appName: APP,
          install_path: '/games/The_Witcher',
          platform: 'osx'
        } as GogInstalledInfo
      ]
    )
    await r.game().install({ path: '/games', platformToInstall: 'Mac' })
    expect(check).toHaveBeenCalledTimes(1)
    const args = check.mock.calls[0]?.[0]
    expect(args).toMatchObject({
      runner: 'gog',
      appName: APP,
      installPath: '/games/The_Witcher',
      title: 'The Witcher',
      prompt: true
    })
    args?.apply(APP, '32')
    await new Promise((resolve) => setImmediate(resolve))
    expect(r.of(RUST_GOG_APPLY_MAC_ARCH)).toEqual([
      { channel: RUST_GOG_APPLY_MAC_ARCH, args: [APP, '32'] }
    ])
  })

  test('a Windows install on macOS makes no arch call', async () => {
    jest.replaceProperty(environment, 'isMac', true)
    const check = jest
      .spyOn(recovery, 'checkInstalledMacArch')
      .mockResolvedValue(undefined)
    const r = rig({ [RUST_GOG_INSTALL]: { status: 'done' } })
    await r.game().install({ path: '/games', platformToInstall: 'Windows' })
    expect(check).not.toHaveBeenCalled()
  })

  test('update sends gog_update with only the overwrites Rust takes and maps its status', async () => {
    const r = rig({ [RUST_GOG_UPDATE]: { status: 'done' } })
    expect(await r.game().update()).toEqual({ status: 'done' })
    expect(
      await r.game().update({
        build: 'b1',
        dlcs: ['d'],
        unattended: true,
        steamOptInDlc: ['s']
      })
    ).toEqual({ status: 'done' })
    expect(r.calls).toEqual([
      { channel: RUST_GOG_UPDATE, args: [APP, null] },
      { channel: RUST_GOG_UPDATE, args: [APP, { build: 'b1', dlcs: ['d'] }] }
    ])
    expect(r.aborts.create).toHaveBeenCalledTimes(2)
    expect(r.aborts.delete).toHaveBeenCalledTimes(2)
  })

  test('update forwards abort and error, so a paused update is not read as done', async () => {
    const abort = rig({ [RUST_GOG_UPDATE]: { status: 'abort' } })
    expect(await abort.game().update()).toEqual({ status: 'abort' })
    const bad = rig({ [RUST_GOG_UPDATE]: { status: 'error', error: 'e' } })
    expect(await bad.game().update()).toEqual({ status: 'error', error: 'e' })
  })

  describe('importGame', () => {
    const element = {
      params: { appName: 'gog-redist' },
      type: 'update'
    }

    test('an answer with an error adds no shortcut and queues nothing', async () => {
      const r = rig({
        [RUST_GOG_IMPORT]: run({ error: 'wrong folder', redistQueue: element })
      })
      expect(await r.game().importGame('/f', 'windows')).toMatchObject({
        error: 'wrong folder'
      })
      expect(addShortcuts).not.toHaveBeenCalled()
      expect(r.addToQueue).not.toHaveBeenCalled()
      expect(logError).toHaveBeenCalledTimes(1)
    })

    test('an aborted answer adds nothing', async () => {
      const r = rig({ [RUST_GOG_IMPORT]: run({ abort: true }) })
      expect(await r.game().importGame('/f', 'windows')).toMatchObject({
        abort: true
      })
      expect(addShortcuts).not.toHaveBeenCalled()
    })

    test('a good answer adds the shortcuts and hands the redistQueue element to the download queue once', async () => {
      const r = rig({
        [RUST_GOG_IMPORT]: run({ redistQueue: element, fullCommand: 'c' })
      })
      const answer = await r.game().importGame('/f', 'windows')
      expect(answer).toEqual({ stdout: '', stderr: '', fullCommand: 'c' })
      expect(r.calls).toEqual([{ channel: RUST_GOG_IMPORT, args: [APP, '/f'] }])
      expect(r.addToQueue).toHaveBeenCalledTimes(1)
      expect(r.addToQueue).toHaveBeenCalledWith(element)
      expect(addShortcuts).toHaveBeenCalledTimes(1)
    })

    test('a redist element already in the queue is not queued twice', async () => {
      const r = rig({ [RUST_GOG_IMPORT]: run({ redistQueue: element }) }, {}, [
        { params: { appName: 'gog-redist' } }
      ])
      await r.game().importGame('/f', 'windows')
      expect(r.addToQueue).not.toHaveBeenCalled()
    })

    test('a shortcut failure is logged and the import still answers', async () => {
      addShortcuts.mockRejectedValue(new Error('no write'))
      const r = rig({ [RUST_GOG_IMPORT]: run() })
      expect(await r.game().importGame('/f', 'windows')).toEqual(run())
      expect(logError).toHaveBeenCalledTimes(1)
    })
  })

  test('repair sends gog_repair and answers the run, logging its error', async () => {
    const r = rig({ [RUST_GOG_REPAIR]: run({ error: 'boom' }) })
    expect(await r.game().repair()).toEqual(run({ error: 'boom' }))
    expect(r.calls).toEqual([{ channel: RUST_GOG_REPAIR, args: [APP] }])
    expect(logError).toHaveBeenCalledTimes(1)
  })

  test('syncSaves sends gog_sync_saves with the locations, or null for none, and answers the text', async () => {
    const r = rig({ [RUST_GOG_SYNC_SAVES]: 'synced' })
    const locations = [{ name: 'n', location: '/l' }]
    expect(await r.game().syncSaves('--skip-upload', '', locations)).toBe(
      'synced'
    )
    await r.game().syncSaves('--skip-upload', '')
    expect(r.calls).toEqual([
      {
        channel: RUST_GOG_SYNC_SAVES,
        args: [{ appName: APP, arg: '--skip-upload', locations }]
      },
      {
        channel: RUST_GOG_SYNC_SAVES,
        args: [{ appName: APP, arg: '--skip-upload', locations: null }]
      }
    ])
  })

  test('getExtraInfo, getAchievements and getGOGPlaytime send their channels', async () => {
    const r = rig({
      [RUST_GOG_EXTRA_INFO]: { reqs: [], releaseDate: 'd' },
      [RUST_GOG_ACHIEVEMENTS]: [{ achievement_key: 'a' }],
      [RUST_GOG_PLAYTIME_GET]: 90
    })
    expect(await r.game().getExtraInfo()).toEqual({
      reqs: [],
      releaseDate: 'd'
    })
    expect(await r.game().getAchievements()).toEqual([{ achievement_key: 'a' }])
    expect(await r.game().getGOGPlaytime()).toBe(90)
    expect(r.calls).toEqual([
      { channel: RUST_GOG_EXTRA_INFO, args: [APP] },
      { channel: RUST_GOG_ACHIEVEMENTS, args: [APP, 'en-US'] },
      { channel: RUST_GOG_PLAYTIME_GET, args: [APP] }
    ])
  })

  test('a playtime Rust has none for is undefined, as the TS answered', async () => {
    const r = rig({ [RUST_GOG_PLAYTIME_GET]: null })
    expect(await r.game().getGOGPlaytime()).toBeUndefined()
  })

  test('forceUninstall sends gog_force_uninstall and logs a failure instead of rejecting', async () => {
    const r = rig({ [RUST_GOG_FORCE_UNINSTALL]: new Error('no') })
    await expect(r.game().forceUninstall()).resolves.toBeUndefined()
    expect(r.calls).toEqual([
      { channel: RUST_GOG_FORCE_UNINSTALL, args: [APP] }
    ])
    expect(logError).toHaveBeenCalledTimes(1)
  })

  test('launch logs one warning and answers false', async () => {
    const r = rig()
    expect(await r.game().launch({} as never)).toBe(false)
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(r.calls).toEqual([])
  })

  test('onInstallOrUpdateOutput logs a warning', () => {
    rig().game().onInstallOrUpdateOutput('installing', 'x', 1)
    expect(logWarning).toHaveBeenCalledTimes(1)
  })

  test('isGameAvailable reads the mirror entry and the install folder', async () => {
    const r = rig()
    expect(await r.game().isGameAvailable()).toBe(false)
    seed(r.mirror, [
      entry({
        is_installed: true,
        install: { install_path: '/definitely/not/here' }
      })
    ])
    expect(await r.game().isGameAvailable()).toBe(false)
    seed(r.mirror, [
      entry({ is_installed: true, install: { install_path: __dirname } })
    ])
    expect(await r.game().isGameAvailable()).toBe(true)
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
    seed(r.mirror, [entry()])
    await r.game().stop()
    expect(kill).toHaveBeenCalledWith(expect.anything(), {
      runner: 'gog',
      key: APP
    })
    expect(shutdown).toHaveBeenCalledTimes(1)
    shutdown.mockClear()
    await r.game().stop(false)
    expect(shutdown).not.toHaveBeenCalled()
  })

  test('getSettings answers the per-game config', async () => {
    expect(await rig().game().getSettings()).toEqual({
      wineVersion: { name: 'w' }
    })
  })
})

// ---- the LibraryManager members ------------------------------------------------------------------------------------------

describe('GogRouterLibrary members', () => {
  test('getGame answers a GogRouterGame for the app', () => {
    const game = rig().library().getGame(APP)
    expect(game).toBeInstanceOf(GogRouterGame)
    expect(game.appName).toBe(APP)
  })

  test('init is a no-op and sends nothing to Rust', async () => {
    const r = rig()
    await r.library().init()
    expect(r.calls).toEqual([])
  })

  test('refresh sends gog_refresh and answers the run result; refreshInstalled rejects when Rust does', async () => {
    const r = rig({
      [RUST_GOG_REFRESH]: run({ stdout: 'out' }),
      [RUST_GOG_REFRESH_INSTALLED]: new Error('gog_refresh_installed:shutdown')
    })
    expect(await r.library().refresh()).toEqual(run({ stdout: 'out' }))
    await expect(r.library().refreshInstalled()).rejects.toThrow('shutdown')
    expect(r.calls.map((c) => c.channel)).toEqual([
      RUST_GOG_REFRESH,
      RUST_GOG_REFRESH_INSTALLED
    ])
  })

  test('getInstallInfo sends gog_install_info with only the options Rust takes, and maps null to undefined', async () => {
    const info = { game: { version: '1' }, manifest: {} }
    const r = rig({ [RUST_GOG_INSTALL_INFO]: info })
    expect(
      await r.library().getInstallInfo(APP, 'Mac', {
        branch: 'b',
        build: '7',
        lang: 'en',
        retries: 2
      })
    ).toEqual(info)
    await r.library().getInstallInfo(APP, 'windows', {})
    expect(r.calls).toEqual([
      {
        channel: RUST_GOG_INSTALL_INFO,
        args: [APP, 'Mac', { branch: 'b', build: '7' }]
      },
      { channel: RUST_GOG_INSTALL_INFO, args: [APP, 'windows', null] }
    ])
    const none = rig({ [RUST_GOG_INSTALL_INFO]: null })
    expect(await none.library().getInstallInfo(APP, 'windows')).toBeUndefined()
  })

  test('listUpdateableGames answers the names, and rejects as the TS did when Rust cannot get a builds list', async () => {
    const r = rig({ [RUST_GOG_LIST_UPDATEABLE]: ['1', '2'] })
    expect(await r.library().listUpdateableGames()).toEqual(['1', '2'])
    const bad = rig({
      [RUST_GOG_LIST_UPDATEABLE]: new Error(
        'gog_list_updateable:builds-unavailable'
      )
    })
    await expect(bad.library().listUpdateableGames()).rejects.toThrow(
      'gog_list_updateable:builds-unavailable'
    )
  })

  test('getLaunchOptions sends gog_launch_options', async () => {
    const r = rig({ [RUST_GOG_LAUNCH_OPTIONS]: [{ name: 'n' }] })
    expect(await r.library().getLaunchOptions(APP)).toEqual([{ name: 'n' }])
    expect(r.calls).toEqual([{ channel: RUST_GOG_LAUNCH_OPTIONS, args: [APP] }])
  })

  test('getExecutable answers the path and rejects with Rust text for a game with none', async () => {
    const r = rig({ [RUST_GOG_EXECUTABLE]: '/g/game.exe' })
    expect(await r.library().getExecutable(APP)).toBe('/g/game.exe')
    const bad = rig({
      [RUST_GOG_EXECUTABLE]: new Error('No play tasks in game metadata')
    })
    await expect(bad.library().getExecutable(APP)).rejects.toThrow(
      'No play tasks in game metadata'
    )
  })

  test('getProductApi sends the expand list and answers the status and data, or null', async () => {
    const r = rig({
      [RUST_GOG_PRODUCT_API]: { status: 200, data: { changelog: 'c' } }
    })
    expect(await r.library().getProductApi(APP, ['changelog'])).toEqual({
      status: 200,
      data: { changelog: 'c' }
    })
    await r.library().getProductApi(APP)
    expect(r.calls.map((c) => c.args)).toEqual([
      [APP, ['changelog']],
      [APP, []]
    ])
    const none = rig({ [RUST_GOG_PRODUCT_API]: null })
    expect(await none.library().getProductApi(APP)).toBeNull()
  })

  test('checkForOfflineInstallerChanges sends gog_check_offline_installer', async () => {
    const r = rig({ [RUST_GOG_CHECK_OFFLINE_INSTALLER]: null })
    await expect(
      r.library().checkForOfflineInstallerChanges(APP)
    ).resolves.toBeUndefined()
    expect(r.calls).toEqual([
      { channel: RUST_GOG_CHECK_OFFLINE_INSTALLER, args: [APP] }
    ])
  })

  test('changeVersionPinnedStatus sends its channel and logs a rejection instead of throwing', async () => {
    const r = rig({
      [RUST_GOG_CHANGE_PINNED_STATUS]: new Error('gog_change_pinned_status:x')
    })
    r.library().changeVersionPinnedStatus(APP, true)
    await new Promise((resolve) => setImmediate(resolve))
    expect(r.calls).toEqual([
      { channel: RUST_GOG_CHANGE_PINNED_STATUS, args: [APP, true] }
    ])
    expect(logWarning).toHaveBeenCalledTimes(1)
  })

  test('installState does nothing, and changeGameInstallPath warns and sends nothing (Rust has no op for it)', async () => {
    const r = rig()
    r.library().installState(APP, false)
    await r.library().changeGameInstallPath(APP, '/p')
    expect(logWarning).toHaveBeenCalledTimes(1)
    expect(r.calls).toEqual([])
  })
})

// ---- the member-surface guard --------------------------------------------------------------------------------------------

const MEMBER_CALL =
  /(?:\blibrary|\blibraryManagers|\bmanagers\.library)(?:\.gog|\[\s*['"]gog['"]\s*\])\s*\??\.\s*([A-Za-z_$][\w$]*)/g

/** The GOG TypeScript island 92.1-16 deletes, and the oracle rigs that drive it: neither is a caller of the router. */
const ISLAND = [
  /^src\/backend\/storeManagers\/gog\/(?!router\/|mirror\/)/,
  /^src\/backend\/testUtils\/gogOracle\//
]

/**
 * Members the router lacks that a live caller outside the island still names, each removed by the plan that owns it: the
 * 92.1-09 cut makes the two Cyberpunk channels native, 92.1-10 drops the boot's queued-playtime drain, and 92.1-14 moves the
 * save-sync dialog's GOG arm to the Rust shim (92.1-16 deletes `save_sync.ts`). The plan that removes a caller deletes its row;
 * a row whose call is already gone is not an error here (92.1-16 empties the list). Nothing else may be missing.
 */
const PENDING_MEMBER_CALLERS: Readonly<Record<string, string>> = {
  'src/backend/gamedetails/dispatch.ts#getCyberpunkMods': '92.1-09',
  'src/backend/gamedetails/dispatch.ts#setCyberpunkModConfig': '92.1-09',
  'src/backend/sidecar/bootstrap.ts#syncQueuedPlaytime': '92.1-10',
  'src/backend/save_sync.ts#getSaveSyncLocation': '92.1-14',
  'src/backend/save_sync.ts#readInfoFile': '92.1-14'
}

/** `file#member` for every member of the GOG library manager a file outside the island calls that the router class lacks. */
function missingMembers(files: readonly StrippedFile[]): string[] {
  const served = new Set(Object.getOwnPropertyNames(GogRouterLibrary.prototype))
  const missing = new Set<string>()
  for (const f of files) {
    if (ISLAND.some((re) => re.test(f.path))) continue
    for (const m of f.code.matchAll(MEMBER_CALL)) {
      const member = m[1] ?? ''
      if (!served.has(member)) missing.add(`${f.path}#${member}`)
    }
  }
  return [...missing].sort()
}

const backendWalk = walkStripped(['src/backend'], { ext: /\.tsx?$/ })
const FILES_FLOOR = 400

describe('member-surface guard (T-92.1-17)', () => {
  test('anti-vacuity: the walk read a real src/backend tree', () => {
    assertAtOrAboveFloor(
      'gogRouter member-surface files',
      backendWalk.count,
      FILES_FLOOR
    )
  })

  test('every member a non-island `src/backend` file calls on the GOG library manager is a router member, bar the pending rows', () => {
    const missing = missingMembers(backendWalk.files).filter(
      (row) => !(row in PENDING_MEMBER_CALLERS)
    )
    expect(missing).toEqual([])
  })

  test('every pending row names the 92.1 plan that removes its caller', () => {
    for (const plan of Object.values(PENDING_MEMBER_CALLERS)) {
      expect(plan).toMatch(/^92\.1-\d\d$/)
    }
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
          "deps.managers.library.gog.runRunnerCommand({})\ndeps.libraryManagers['gog'].commandToArgsArray(x)\nlibraryManagers.gog.getGameInfo('a')"
        )
      ])
    ).toEqual([
      'src/backend/planted.ts#commandToArgsArray',
      'src/backend/planted.ts#runRunnerCommand'
    ])
    // A call from where the island lives is the island's own; a call from the router's own folder is reported like any other.
    expect(
      missingMembers([
        plant(
          'src/backend/storeManagers/gog/games.ts',
          'this.deps.libraryManagers.gog.runRunnerCommand({})'
        ),
        plant(
          'src/backend/storeManagers/gog/router/gogRouterGame.ts',
          'this.deps.libraryManagers.gog.runRunnerCommand({})'
        )
      ])
    ).toEqual([
      'src/backend/storeManagers/gog/router/gogRouterGame.ts#runRunnerCommand'
    ])
  })
})

// ---- the source shape ----------------------------------------------------------------------------------------------------

describe('source shape (the router holds no state, so two members on one title share nothing)', () => {
  const routerFiles = walkStripped(['src/backend/storeManagers/gog/router'], {
    ext: /\.ts$/
  }).files

  test('anti-vacuity: both router files were scanned', () => {
    expect(routerFiles.map((f) => f.path).sort()).toEqual([
      'src/backend/storeManagers/gog/router/gogRouterGame.ts',
      'src/backend/storeManagers/gog/router/gogRouterLibrary.ts'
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
        /gog\/(games|library|user|setup|redist|presence|windowsElevation|keepSaves|resumeProgress|constants|stores)['/]/
      )
    }
  })

  test('the source-shape detector sees a planted module-level let and a Map', () => {
    expect(/^let\s/m.test('const a = 1\nlet cache\n')).toBe(true)
    expect(/new Map\(/.test('const m = new Map()')).toBe(true)
  })
})
