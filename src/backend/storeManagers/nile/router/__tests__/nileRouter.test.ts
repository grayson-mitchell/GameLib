/**
 * The Amazon router pair (Phase 92.3, 92.3-09, D-21, D-12): `NileRouterGame` and `NileRouterLibrary`. Rust is a scripted
 * `requestRustInvoke` answering by channel; the library is a real mirror seeded the way Rust's snapshot seeds it; the cross-store
 * utils the router calls after a Rust op are spied on their own modules (`jest.spyOn`, no module mocks: the backend DI ratchet).
 *
 * The facade replay holds the router to what the TypeScript manager answered: every case of `golden/facade/` (recorded from the TS
 * by `facade.oracle.test.ts` before it is deleted) is replayed over a mirror seeded from the case's own library, and the compared
 * count is printed against the MANIFEST floor. Nile's `deltas.json` is empty: no facade answer changes.
 *
 * The rest holds the pair to what it is for: the member tests (one shim call per member and the TS post-steps it owes), the
 * member-surface guards (every member of the TypeScript classes and every member the rest of the backend calls is a router member,
 * bar the rows Rust owns or a later plan removes), and the source-shape check (nothing in either file two members could share).
 */
import { readdirSync, readFileSync } from 'fs'
import { join } from 'path'
import type { ManagerDeps } from 'backend/services/types'
import type { GameSettings } from 'common/types'
import type { NileGameInfo, NileInstallMetadataInfo } from 'common/types/nile'
import { assertAtOrAboveFloor } from 'backend/testUtils/censusFloor'
import { walkStripped, type StrippedFile } from 'backend/testUtils/infoPortGate'
import * as environment from 'backend/constants/environment'
import * as logger from 'backend/logger'
import * as shortcuts from 'backend/humbleshortcuts/shortcuts'
import { createNileRuntime } from '../../nileRuntime'
import type { NileMirrorGame } from '../../mirror/NileLibraryMirror'
import { NileRouterGame } from '../nileRouterGame'
import { NileRouterLibrary } from '../nileRouterLibrary'

const APP = 'oracle-app-0001'

interface Managers {
  [runner: string]: {
    getListOfGames: () => unknown[]
    getGame?: (id: string) => { getGameInfo: () => { title: string } }
  }
}

interface Call {
  channel: string
  args: unknown[]
}

/** A scripted Rust: each channel answers its script entry (a value, a function of the args, or an Error to reject with). */
function rig(
  answers: Record<string, unknown> = {},
  libraryManagers: Managers = {},
  config: Record<string, unknown> = {}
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
  const nileRuntime = createNileRuntime()
  const settings = { wineVersion: { name: 'w' } } as unknown as GameSettings
  const aborts = { create: jest.fn(), delete: jest.fn() }
  const sendFrontendMessage = jest.fn()
  const deps = {
    requestRustInvoke,
    nileRuntime,
    libraryManagers,
    aborts,
    sendFrontendMessage,
    gameConfigs: { get: () => ({ config: settings, getSettings: jest.fn() }) },
    paths: { userHome: '/home/u', appFolder: '/home/u/gamelib' },
    config: { getSettings: () => ({ defaultInstallPath: '/games', ...config }) }
  } as unknown as ManagerDeps
  const of = (channel: string) => calls.filter((c) => c.channel === channel)
  return {
    deps,
    calls,
    of,
    aborts,
    sendFrontendMessage,
    libraryManagers,
    mirror: nileRuntime.mirror,
    game: (appName: string = APP) => new NileRouterGame(appName, deps),
    library: () => new NileRouterLibrary(deps)
  }
}

type Rig = ReturnType<typeof rig>

/** Seeds the mirror as Rust's boot snapshot does. */
function seed(
  mirror: Rig['mirror'],
  entries: NileGameInfo[],
  installed: NileInstallMetadataInfo[] = []
) {
  mirror.applySnapshot({
    rev: 1,
    entries: entries as NileMirrorGame[],
    installed: installed.map((info) => ({
      appName: info.id,
      info: { ...info }
    }))
  })
}

const entry = (over: Partial<NileGameInfo> = {}): NileGameInfo => ({
  runner: 'nile',
  app_name: APP,
  title: 'Oracle App A',
  art_cover: 'https://example.invalid/cover.png',
  art_square: 'https://example.invalid/square.png',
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
  'gamelib-nile',
  'tests',
  'fixtures',
  'golden',
  'facade'
)

interface FacadeGolden {
  case: string
  platform: 'darwin' | 'linux' | 'win32'
  call: { target: 'library' | 'game'; member: string; args: string[] }
  seed: {
    library: NileGameInfo[]
    installedJson: NileInstallMetadataInfo[]
  }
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

function replay(c: FacadeGolden): { result: unknown; logs: unknown[] } {
  const r = rig()
  seed(r.mirror, c.seed.library, c.seed.installedJson)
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
  // The recorded order is by level, as the oracle collected them: info, warning, error.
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
      'nileRouter facade cases',
      facade.cases.length,
      facade.floor
    )
  })

  test('no recorded answer was changed by the crate (deltas.json is empty)', () => {
    const deltas = JSON.parse(
      readFileSync(join(FACADE_DIR, 'deltas.json'), 'utf8')
    ) as Record<string, unknown>
    expect(Object.keys(deltas)).toEqual([])
  })

  test.each(facade.cases.map((c) => [c.case, c] as const))('%s', (_id, c) => {
    const { result, logs } = replay(c)
    expect(result).toEqual(c.result)
    expect(logs).toEqual(c.logs)
  })

  test('a miss logs the info line then the error line once each, and the game adds its own error', () => {
    const r = rig()
    seed(r.mirror, [entry()])
    expect(r.library().getGameInfo('Missing')).toBeUndefined()
    expect(logInfo).toHaveBeenCalledTimes(1)
    expect(logError).toHaveBeenCalledTimes(1)
    logInfo.mockClear()
    logError.mockClear()
    expect(r.game('Missing').getGameInfo().app_name).toBe('')
    expect(logInfo).toHaveBeenCalledTimes(1)
    expect(logError).toHaveBeenCalledTimes(2)
  })

  test('prints the compared count against the floor', () => {
    let compared = 0
    for (const c of facade.cases) {
      const { result, logs } = replay(c)
      expect({ result, logs }).toEqual({ result: c.result, logs: c.logs })
      compared++
    }
    assertAtOrAboveFloor('nileRouter facade compared', compared, facade.floor)
    process.stdout.write(
      `facade golden: compared ${compared} floor ${facade.floor}\n`
    )
  })
})

// ---- the uninstall post-steps ---------------------------------------------------------------------------------------------

describe('NileRouterGame.uninstall: the shortcut inputs are read before Rust removes the install', () => {
  const installedEntry = () =>
    entry({
      is_installed: true,
      install: { install_path: '/games/Oracle App A', platform: 'Windows' }
    })

  /** What each post-step was told the game's install path was, in call order. */
  function trace() {
    const order: string[] = []
    const paths: Array<string | undefined> = []
    const record =
      (name: string) =>
      (_deps: unknown, game: { getGameInfo: () => NileGameInfo }) => {
        order.push(name)
        paths.push(game.getGameInfo().install.install_path)
        return Promise.resolve(undefined)
      }
    removeShortcuts.mockImplementation(record('removeShortcuts'))
    removeNonSteamGame.mockImplementation(record('removeNonSteamGame'))
    return { order, paths }
  }

  test('a done uninstall reads the entry first, calls nile_uninstall, then runs removeShortcuts and removeNonSteamGame with the install path read before', async () => {
    const t = trace()
    // Rust's uninstall as it behaves: the library loses the install path, then the run answers.
    const r: Rig = rig({
      nile_uninstall: () => {
        seed(r.mirror, [entry()])
        return run()
      }
    })
    seed(r.mirror, [installedEntry()])
    expect(await r.game().uninstall({})).toEqual(run())
    expect(r.calls).toEqual([{ channel: 'nile_uninstall', args: [APP] }])
    // The mirror no longer holds the install path, yet both steps were told the path from before the call.
    expect(r.mirror.game(APP)?.install.install_path).toBeUndefined()
    expect(t.order).toEqual(['removeShortcuts', 'removeNonSteamGame'])
    expect(t.paths).toEqual(['/games/Oracle App A', '/games/Oracle App A'])
  })

  test.each([
    ['failed', { error: 'boom' }],
    ['aborted', { abort: true }]
  ])('a %s uninstall runs neither post-step', async (_name, over) => {
    const r = rig({ nile_uninstall: run(over) })
    seed(r.mirror, [installedEntry()])
    const answer = await r.game().uninstall({})
    expect(answer).toEqual(run(over))
    expect(removeShortcuts).not.toHaveBeenCalled()
    expect(removeNonSteamGame).not.toHaveBeenCalled()
  })

  test('the uninstall answers the TS ExecResult unchanged and sends nothing else to Rust', async () => {
    const r = rig({ nile_uninstall: run({ stdout: 'removed' }) })
    seed(r.mirror, [installedEntry()])
    expect(await r.game().uninstall({ shouldRemovePrefix: true })).toEqual(
      run({ stdout: 'removed' })
    )
    expect(r.calls).toEqual([{ channel: 'nile_uninstall', args: [APP] }])
  })
})

// ---- the Game members ------------------------------------------------------------------------------------------------------

/** Lets the fire-and-forget promise chains the router starts settle. */
const flush = () => new Promise<void>((resolve) => setImmediate(resolve))

describe('NileRouterGame members', () => {
  describe('importGame', () => {
    test('a done import sends nile_import and starts addShortcuts without awaiting it', async () => {
      const r = rig({ nile_import: run({ stdout: 'ok' }) })
      // An add that never settles: an awaited one would hang the import.
      addShortcuts.mockReturnValue(new Promise(() => undefined))
      expect(await r.game().importGame('/games/A')).toEqual(
        run({ stdout: 'ok' })
      )
      expect(r.calls).toEqual([
        { channel: 'nile_import', args: [APP, '/games/A'] }
      ])
      expect(addShortcuts).toHaveBeenCalledTimes(1)
    })

    test.each([
      ['failed', { error: 'ERROR [IMPORT]' }],
      ['aborted', { abort: true }]
    ])('a %s import adds no shortcuts', async (_name, over) => {
      const r = rig({ nile_import: run(over) })
      expect(await r.game().importGame('/games/A')).toEqual(run(over))
      expect(addShortcuts).not.toHaveBeenCalled()
    })

    test('a shortcut failure after a done import is logged and never fails it', async () => {
      const r = rig({ nile_import: run() })
      addShortcuts.mockRejectedValue(new Error('no desktop'))
      expect(await r.game().importGame('/games/A')).toEqual(run())
      await flush()
      expect(logWarning).toHaveBeenCalledTimes(1)
    })
  })

  describe('install and update run under the abort registry', () => {
    test('install sends the typed hand-off, holds the app name in the registry for the run only, then adds shortcuts', async () => {
      const held: boolean[] = []
      const r: Rig = rig(
        {
          nile_install: () => {
            held.push(
              r.aborts.create.mock.calls.length === 1 &&
                r.aborts.delete.mock.calls.length === 0
            )
            return { status: 'done' }
          }
        },
        {},
        { maxWorkers: 4 }
      )
      expect(
        await r.game().install({
          path: '/games',
          platformToInstall: 'Windows'
        } as Parameters<NileRouterGame['install']>[0])
      ).toEqual({ status: 'done' })
      expect(r.calls).toEqual([
        {
          channel: 'nile_install',
          args: [
            {
              appName: APP,
              path: '/games',
              platformToInstall: 'Windows',
              maxWorkers: 4
            }
          ]
        }
      ])
      expect(held).toEqual([true])
      expect(r.aborts.create).toHaveBeenCalledWith(APP)
      expect(r.aborts.delete).toHaveBeenCalledWith(APP)
      expect(addShortcuts).toHaveBeenCalledTimes(1)
    })

    test('an unset worker count and platform are left out of the install request, not sent as undefined', async () => {
      const r = rig({ nile_install: { status: 'done' } })
      await r
        .game()
        .install({ path: '/games' } as Parameters<NileRouterGame['install']>[0])
      expect(r.calls[0]?.args).toEqual([{ appName: APP, path: '/games' }])
    })

    test('the registry entry goes when the call rejects, and the install rejects with it (no TS fallback)', async () => {
      const r = rig({ nile_install: new Error('nile_install:failed') })
      await expect(
        r
          .game()
          .install({ path: '/games' } as Parameters<
            NileRouterGame['install']
          >[0])
      ).rejects.toThrow('nile_install:failed')
      expect(r.aborts.delete).toHaveBeenCalledWith(APP)
      expect(addShortcuts).not.toHaveBeenCalled()
    })

    test.each([
      [{ status: 'abort' }, { status: 'abort' }],
      [
        { status: 'error', error: 'setup failed' },
        { status: 'error', error: 'setup failed' }
      ],
      [{ status: 'error' }, { status: 'error' }]
    ])('install %j answers %j and adds no shortcuts', async (rust, want) => {
      const r = rig({ nile_install: rust })
      expect(
        await r
          .game()
          .install({ path: '/games' } as Parameters<
            NileRouterGame['install']
          >[0])
      ).toEqual(want)
      expect(addShortcuts).not.toHaveBeenCalled()
    })

    test('update sends [appName, maxWorkers | null] under the registry and adds shortcuts after a done', async () => {
      const r = rig({ nile_update: { status: 'done' } }, {}, { maxWorkers: 2 })
      expect(await r.game().update()).toEqual({ status: 'done' })
      expect(r.calls).toEqual([{ channel: 'nile_update', args: [APP, 2] }])
      expect(r.aborts.create).toHaveBeenCalledWith(APP)
      expect(r.aborts.delete).toHaveBeenCalledWith(APP)
      expect(addShortcuts).toHaveBeenCalledTimes(1)
      const unset = rig({ nile_update: { status: 'abort' } })
      expect(await unset.game().update()).toEqual({ status: 'abort' })
      expect(unset.calls[0]?.args).toEqual([APP, null])
    })

    test('repair runs under the registry and answers the run unchanged', async () => {
      const r = rig({ nile_repair: run({ error: 'verify failed' }) })
      expect(await r.game().repair()).toEqual(run({ error: 'verify failed' }))
      expect(r.calls).toEqual([{ channel: 'nile_repair', args: [APP] }])
      expect(r.aborts.create).toHaveBeenCalledWith(APP)
      expect(r.aborts.delete).toHaveBeenCalledWith(APP)
    })
  })

  describe('moveInstall hands Rust the census and no runner host', () => {
    const installed = (app_name: string, install_path: string) => ({
      app_name,
      is_installed: true,
      install: { install_path }
    })
    const managers = (): Managers => ({
      legendary: {
        getListOfGames: () => [installed('Other', '/Games/Epic/Other')]
      },
      nile: {
        getListOfGames: () => [
          installed(APP, '/Games/Amazon/Self'),
          installed('sibling', '/Games/Amazon/Sibling')
        ]
      }
    })

    test('sends [appName, path, { knownInstalls, protectedRoots }] with the other installs and maps the status', async () => {
      const r = rig({ nile_move_install: { status: 'done' } }, managers())
      expect(await r.game().moveInstall('/new')).toEqual({ status: 'done' })
      expect(r.calls).toEqual([
        {
          channel: 'nile_move_install',
          args: [
            APP,
            '/new',
            {
              knownInstalls: [
                { key: 'legendary:Other', path: '/Games/Epic/Other' },
                { key: 'nile:sibling', path: '/Games/Amazon/Sibling' }
              ],
              protectedRoots: expect.arrayContaining([
                '/home/u',
                '/games'
              ]) as unknown
            }
          ]
        }
      ])
      const bad = rig(
        { nile_move_install: { status: 'error', error: 'nope' } },
        managers()
      )
      expect(await bad.game().moveInstall('/new')).toEqual({
        status: 'error',
        error: 'nope'
      })
    })

    test('a store that cannot list sends knownInstalls null, which Rust refuses the move on', async () => {
      const broken: Managers = {
        ...managers(),
        legendary: {
          getListOfGames: (): never => {
            throw new Error('no list')
          }
        }
      }
      const r = rig({ nile_move_install: { status: 'error' } }, broken)
      await r.game().moveInstall('/new')
      expect(r.calls[0]?.args[2]).toEqual({
        knownInstalls: null,
        protectedRoots: expect.any(Array) as unknown
      })
    })

    test('the census is built when the call starts', async () => {
      const list = managers()
      const r = rig({ nile_move_install: { status: 'done' } }, list)
      const pending = r.game().moveInstall('/new')
      list.legendary = {
        getListOfGames: () => [installed('late', '/Games/Epic/late')]
      }
      await pending
      const sent = r.calls[0]?.args[2] as { knownInstalls: { key: string }[] }
      expect(sent.knownInstalls.map((k) => k.key)).toEqual([
        'legendary:Other',
        'nile:sibling'
      ])
    })
  })

  describe('stop, forceUninstall and the fixed members', () => {
    test('stop ends a run under the app name, then the tracked game run with the wine flag', async () => {
      const r = rig({ nile_stop: { aborted: false }, nile_stop_game: null })
      await r.game().stop(false)
      expect(r.calls).toEqual([
        { channel: 'nile_stop', args: [APP] },
        { channel: 'nile_stop_game', args: [APP, false] }
      ])
      const wine = rig({ nile_stop: { aborted: false }, nile_stop_game: null })
      await wine.game().stop()
      expect(wine.calls[1]?.args).toEqual([APP, true])
    })

    test('a rejected nile_stop is logged and nile_stop_game still runs', async () => {
      const r = rig({ nile_stop: new Error('lost'), nile_stop_game: null })
      await expect(r.game().stop()).resolves.toBeUndefined()
      expect(r.of('nile_stop_game')).toHaveLength(1)
      expect(logWarning).toHaveBeenCalledTimes(1)
    })

    test('forceUninstall is one shim call and a rejection is logged, never thrown', async () => {
      const r = rig({ nile_force_uninstall: null })
      await r.game().forceUninstall()
      expect(r.calls).toEqual([
        { channel: 'nile_force_uninstall', args: [APP] }
      ])
      const bad = rig({ nile_force_uninstall: new Error('io') })
      await expect(bad.game().forceUninstall()).resolves.toBeUndefined()
      expect(logError).toHaveBeenCalledTimes(1)
    })

    test('isNative is the host, whatever the title; syncSaves, launch and the output hook are the TS answers', async () => {
      const r = rig()
      expect(r.game('anything').isNative()).toBe(false)
      jest.replaceProperty(environment, 'isWindows', true)
      expect(r.game('anything').isNative()).toBe(true)
      expect(await r.game().syncSaves()).toBe('')
      expect(await r.game().launch({} as never)).toBe(false)
      r.game().onInstallOrUpdateOutput('installing', '', 0)
      expect(logWarning).toHaveBeenCalledTimes(2)
      expect(r.calls).toEqual([])
    })

    test('getExtraInfo reads the description and release date off the mirror entry', async () => {
      const r = rig()
      seed(r.mirror, [
        entry({
          description: 'A game',
          extra: { reqs: [], releaseDate: '2020' }
        })
      ])
      expect(await r.game().getExtraInfo()).toEqual({
        reqs: [],
        about: { description: 'A game', shortDescription: 'A game' },
        releaseDate: '2020'
      })
      expect(r.calls).toEqual([])
    })
  })
})

describe('NileRouterLibrary members', () => {
  test('getGame answers a router game for the title', () => {
    const r = rig()
    expect(r.library().getGame('x')).toBeInstanceOf(NileRouterGame)
  })

  test('init, getLaunchOptions and the mirror reads send nothing to Rust', async () => {
    const r = rig()
    seed(r.mirror, [entry()])
    await r.library().init()
    expect(r.library().getLaunchOptions()).toEqual([])
    expect(r.library().getListOfGames()).toHaveLength(1)
    expect(r.calls).toEqual([])
  })

  test('refresh and refreshInstalled are one shim call each', async () => {
    const r = rig({
      nile_refresh: run({ stdout: 'synced' }),
      nile_refresh_installed: null
    })
    expect(await r.library().refresh()).toEqual(run({ stdout: 'synced' }))
    await r.library().refreshInstalled()
    expect(r.calls).toEqual([
      { channel: 'nile_refresh', args: [] },
      { channel: 'nile_refresh_installed', args: [] }
    ])
  })

  test('getInstallInfo and listUpdateableGames answer what Rust answers; a failure rejects', async () => {
    const r = rig({
      nile_install_info: { manifest: { download_size: 1, disk_size: 2 } },
      nile_list_updates: ['a', 'b']
    })
    expect(await r.library().getInstallInfo(APP)).toEqual({
      manifest: { download_size: 1, disk_size: 2 }
    })
    expect(await r.library().listUpdateableGames()).toEqual(['a', 'b'])
    expect(r.calls.map((c) => [c.channel, c.args])).toEqual([
      ['nile_install_info', [APP]],
      ['nile_list_updates', []]
    ])
    const bad = rig({
      nile_install_info: new Error('nile_install_info:failed')
    })
    await expect(bad.library().getInstallInfo(APP)).rejects.toThrow(
      'nile_install_info:failed'
    )
  })

  test('changeGameInstallPath is awaited; the sync members start their shim call and log a rejection', async () => {
    const r = rig({
      nile_change_install_path: null,
      nile_change_version_pinned_status: new Error('x'),
      nile_install_state: new Error('y')
    })
    await r.library().changeGameInstallPath(APP, '/new')
    r.library().changeVersionPinnedStatus(APP, true)
    r.library().installState(APP, false)
    await flush()
    expect(r.calls).toEqual([
      { channel: 'nile_change_install_path', args: [APP, '/new'] },
      { channel: 'nile_change_version_pinned_status', args: [APP, true] },
      { channel: 'nile_install_state', args: [APP, false] }
    ])
    expect(logWarning).toHaveBeenCalledTimes(2)
  })
})

// ---- the member-surface guard --------------------------------------------------------------------------------------------

/**
 * The public members of a TypeScript class, read from its source: the lines at the class body's own indent that open a method or an
 * arrow-function field and carry no `private` modifier. Derived by reading the class, not from a hand list.
 */
function publicMembers(source: string, classStart: RegExp): string[] {
  const start = source.search(classStart)
  if (start < 0) return []
  const members = new Set<string>()
  for (const line of source.slice(start).split('\n').slice(1)) {
    if (/^}/.test(line)) break
    const m =
      /^ {2}(?!private\b|protected\b)(?:public\s+|static\s+|readonly\s+|async\s+|get\s+|set\s+)*([A-Za-z_$][\w$]*)\s*(?:[(<=:])/.exec(
        line
      )
    if (m?.[1] && m[1] !== 'constructor') members.add(m[1])
  }
  return [...members].sort()
}

const read = (path: string): string =>
  readFileSync(join(__dirname, '..', '..', path), 'utf8')

/**
 * Members of the TypeScript nile classes the router deliberately lacks, each because Rust owns the work (the library load, the
 * install metadata read, the fuel.json read and the one runner entry point) and a later plan removes the last TS caller.
 */
const RUST_OWNED: { library: readonly string[]; game: readonly string[] } = {
  library: [
    'fetchFuelJSON',
    'getInstallMetadata',
    'loadGamesInAccount',
    'removeFromInstalledConfig',
    'runRunnerCommand'
  ],
  game: []
}

describe('member guard: every member of the TS class is a router member, bar the rows Rust owns', () => {
  const gameClass = /^export default class NileGameManager\b/m
  const libraryClass = /^export default class NileLibraryManager\b/m
  const routerGame = Object.getOwnPropertyNames(NileRouterGame.prototype)
  const routerLibrary = Object.getOwnPropertyNames(NileRouterLibrary.prototype)

  test('the readers see the TS classes (anti-vacuity)', () => {
    expect(publicMembers(read('games.ts'), gameClass).length).toBeGreaterThan(
      15
    )
    expect(
      publicMembers(read('library.ts'), libraryClass).length
    ).toBeGreaterThan(12)
  })

  test('every public member of the TS NileGame is on NileRouterGame', () => {
    const missing = publicMembers(read('games.ts'), gameClass).filter(
      (m) => !routerGame.includes(m)
    )
    expect(missing).toEqual([...RUST_OWNED.game])
  })

  test('every public member of the TS library manager is on NileRouterLibrary, bar the Rust-owned rows', () => {
    const missing = publicMembers(read('library.ts'), libraryClass).filter(
      (m) => !routerLibrary.includes(m)
    )
    expect(missing).toEqual([...RUST_OWNED.library].sort())
  })

  test('the detector sees a planted member the router lacks', () => {
    const planted =
      'export default class NileGameManager {\n  constructor(private x: number) {}\n  planted() {}\n  private hidden() {}\n  async stop(): Promise<void> {}\n}\n'
    const found = publicMembers(planted, gameClass)
    expect(found).toEqual(['planted', 'stop'])
    expect(found.filter((m) => !routerGame.includes(m))).toEqual(['planted'])
  })
})

const MEMBER_CALL =
  /(?:\blibrary|\blibraryManagers|\bmanagers\.library)(?:\.nile|\[\s*['"]nile['"]\s*\])\s*\??\.\s*([A-Za-z_$][\w$]*)/g

/**
 * Members the router lacks that a live caller outside the TS nile folder still names, each removed by the plan that owns the caller.
 * Keyed `file#member`; a row must name the 92.3 plan that removes its caller.
 */
const PENDING_MEMBER_CALLERS: Readonly<Record<string, string>> = {
  // The sign-in probe pass moves to Rust in 92.3-08.
  'src/backend/signInProbe/runnerProbes.ts#runRunnerCommand': '92.3-08',
  // `getNileVersion` goes native over `nile_version` in 92.3-15.
  'src/backend/utils/helperBinaries/index.ts#runRunnerCommand': '92.3-15'
}

/** `file#member` for every member of the nile library manager a file calls that the router class lacks. */
function missingMembers(files: readonly StrippedFile[]): string[] {
  const served = new Set(
    Object.getOwnPropertyNames(NileRouterLibrary.prototype)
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
// 97.3-16: the walk read 389 files (anti-vacuity only; never lower it).
const FILES_FLOOR = 389

/** The TS nile manager's own files: the code the router replaces, deleted by 92.3-16, so what it calls is not a live caller. */
const isTsNileManager = (path: string): boolean =>
  path.startsWith('src/backend/storeManagers/nile/') &&
  !path.startsWith('src/backend/storeManagers/nile/router/')

describe('member-surface guard (T-92.1-17 shape)', () => {
  test('anti-vacuity: the walk read a real src/backend tree', () => {
    assertAtOrAboveFloor(
      'nileRouter member-surface files',
      backendWalk.count,
      FILES_FLOOR
    )
  })

  test('every member a `src/backend` file calls on the nile library manager is a router member, bar the pending rows', () => {
    const missing = missingMembers(
      backendWalk.files.filter((f) => !isTsNileManager(f.path))
    ).filter((row) => !(row in PENDING_MEMBER_CALLERS))
    expect(missing).toEqual([])
  })

  test('every pending row names the 92.3 plan that removes its caller, and still has a caller', () => {
    for (const [row, plan] of Object.entries(PENDING_MEMBER_CALLERS)) {
      expect(plan).toMatch(/^92\.3-\d\d$/)
      expect(missingMembers(backendWalk.files)).toContain(row)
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
          "deps.managers.library.nile.runRunnerCommand({})\ndeps.libraryManagers['nile'].fetchFuelJSON(x)\nlibraryManagers.nile.getGameInfo('a')"
        )
      ])
    ).toEqual([
      'src/backend/planted.ts#fetchFuelJSON',
      'src/backend/planted.ts#runRunnerCommand'
    ])
  })
})

// ---- the source shape ----------------------------------------------------------------------------------------------------

describe('source shape (the router holds no state, so two members on one title share nothing)', () => {
  const routerFiles = walkStripped(['src/backend/storeManagers/nile/router'], {
    ext: /\.ts$/
  }).files

  test('anti-vacuity: both router files were scanned', () => {
    expect(routerFiles.map((f) => f.path).sort()).toEqual([
      'src/backend/storeManagers/nile/router/nileRouterGame.ts',
      'src/backend/storeManagers/nile/router/nileRouterLibrary.ts'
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

  test('neither file imports the TypeScript manager it replaces, a store or a process spawner, or sets a store key', () => {
    for (const f of routerFiles) {
      expect(f.code).not.toMatch(
        /nile\/(games|library|user|setup|stores|windowsPostInstall)['/]/
      )
      expect(f.code).not.toMatch(/child_process|spawn|nileConfigStore/)
      expect(f.code).not.toMatch(/\.set\(/)
    }
  })

  test('the source-shape detector sees a planted module-level let and a Map', () => {
    expect(/^let\s/m.test('const a = 1\nlet cache\n')).toBe(true)
    expect(/new Map\(/.test('const m = new Map()')).toBe(true)
  })
})
