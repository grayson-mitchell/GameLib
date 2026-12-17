/**
 * 66.1-23 (D-02 / MH-2): the five library managers and the launcher are built once per boot by
 * createStoreManagers(deps); importing storeManagers/index.ts constructs nothing. Zero jest.mock:
 * every collaborator is a createTestServices piece, a scripted runner or a real runner on a fake
 * HOME.
 */
import { readFileSync } from 'fs'
import { join } from 'path'

import { initHeadless } from 'backend/logger'
import type { DownloadQueueClient } from 'backend/downloads/queueClient'
import type { ManagerDeps } from 'backend/services/types'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import {
  createTestManagerDeps,
  createTestServices
} from 'backend/testUtils/testServices'
import type { GameInfo, Runner } from 'common/types'
import type { Game } from 'common/types/game_manager'
import { createStoreManagers } from '..'
import { GogRouterGame } from '../gog/router/gogRouterGame'
import { GogRouterLibrary } from '../gog/router/gogRouterLibrary'
import { LegendaryRouterLibrary } from '../legendary/router/legendaryRouterLibrary'
import { NileRouterGame } from '../nile/router/nileRouterGame'
import { NileRouterLibrary } from '../nile/router/nileRouterLibrary'
import { SideloadRouterGame } from '../sideload/router/sideloadRouterGame'
import { SideloadRouterLibrary } from '../sideload/router/sideloadRouterLibrary'
import SteamLibraryManager from '../steam/library'

const flush = () => new Promise((resolve) => setImmediate(resolve))
const RUNNERS: Runner[] = ['sideload', 'gog', 'legendary', 'nile', 'steam']

type Built = ReturnType<typeof createStoreManagers>

function build(over: Partial<Parameters<typeof createStoreManagers>[0]> = {}) {
  const fakes = createTestServices()
  return createStoreManagers({
    sendFrontendMessage: fakes.host.sendFrontendMessage,
    requestRustInvoke: fakes.host.requestRustInvoke,
    stores: fakes.stores,
    commandRunner: fakes.commandRunner,
    spawnAsync: fakes.spawnAsync,
    runner: fakes.runner,
    clock: fakes.clock,
    getQueueClient: () => {
      throw new Error('unscripted call: getQueueClient')
    },
    config: fakes.config,
    gameConfigs: fakes.gameConfigs,
    paths: fakes.paths,
    appInfo: fakes.appInfo,
    dialogs: fakes.host.dialogs,
    openExternal: fakes.host.openExternal,
    notifications: fakes.host.notifications,
    appState: fakes.host.appState,
    imageTools: fakes.host.imageTools,
    onlineMonitor: fakes.onlineMonitor,
    steamLaunchRuntime: fakes.steamLaunchRuntime,
    steamInstallRuntime: fakes.steamInstallRuntime,
    gogRuntime: fakes.gogRuntime,
    legendaryRuntime: fakes.legendaryRuntime,
    nileRuntime: fakes.nileRuntime,
    infoCaches: fakes.infoCaches,
    aborts: fakes.aborts,
    appRuntime: fakes.appRuntime,
    miscRuntime: fakes.miscRuntime,
    windowRaiser: fakes.windowRaiser,
    steamSession: fakes.steamSession,
    steamBottle: fakes.steamBottle,
    steamUser: fakes.steamUser,
    loginWindowSeam: fakes.loginWindowSeam,
    ...over
  })
}

const depsOf = (manager: unknown) => (manager as { deps: ManagerDeps }).deps

describe('createStoreManagers: late-bound map (RESEARCH Pattern B)', () => {
  beforeAll(() => {
    initHeadless()
  })

  it('builds all five runners and hands every manager the SAME map by reference', () => {
    const built: Built = build()
    expect(Object.keys(built.library).sort()).toEqual([...RUNNERS].sort())
    for (const runner of RUNNERS) {
      expect(depsOf(built.library[runner]).libraryManagers).toBe(built.library)
    }
    expect(built.launchHooks).toBeDefined()
    expect(typeof built.launcher.launchEventCallback).toBe('function')
  })

  it('library.legendary is the Rust-backed router, not the TS manager (91.2-28)', () => {
    const built: Built = build()
    expect(built.library.legendary).toBeInstanceOf(LegendaryRouterLibrary)
  })

  it('library.gog is the Rust-backed router (92.1-10); the TS manager is deleted (92.1-16)', () => {
    const built: Built = build()
    expect(built.library.gog).toBeInstanceOf(GogRouterLibrary)
    expect(Object.getPrototypeOf(built.library.gog)).toBe(
      GogRouterLibrary.prototype
    )
  })

  it('the GOG slot hands out router games: getGame answers a GogRouterGame bound to the same deps', () => {
    const built: Built = build()
    const game = built.library.gog.getGame('1207658930') as unknown
    expect(game).toBeInstanceOf(GogRouterGame)
    expect((game as GogRouterGame).appName).toBe('1207658930')
    expect((game as GogRouterGame).deps).toBe(depsOf(built.library.gog))
  })

  it('library.nile is the Rust-backed router (92.3-12); the TS manager is constructed by nothing (deleted in 92.3-16)', () => {
    const built: Built = build()
    expect(built.library.nile).toBeInstanceOf(NileRouterLibrary)
    expect(Object.getPrototypeOf(built.library.nile)).toBe(
      NileRouterLibrary.prototype
    )
  })

  it('the nile slot hands out router games: getGame answers a NileRouterGame', () => {
    const built: Built = build()
    const game = built.library.nile.getGame('amzn1.adg.product.x') as unknown
    expect(game).toBeInstanceOf(NileRouterGame)
  })

  it('library.sideload is the Rust-backed router (92.3-12); the TS manager is constructed by nothing (deleted in 92.3-18)', () => {
    const built: Built = build()
    expect(built.library.sideload).toBeInstanceOf(SideloadRouterLibrary)
    expect(Object.getPrototypeOf(built.library.sideload)).toBe(
      SideloadRouterLibrary.prototype
    )
  })

  it('the sideload slot hands out router games: getGame answers a SideloadRouterGame', () => {
    const built: Built = build()
    const game = built.library.sideload.getGame('app-s') as unknown
    expect(game).toBeInstanceOf(SideloadRouterGame)
  })

  it('buildLaunchHooks answers nile: {} (the setup runs in Rust through the prefix hook, 92.3-10)', () => {
    const built: Built = build()
    expect(built.launchHooks.nile).toEqual({})
  })

  it('managers reach the launcher that was built beside them', () => {
    const built = build()
    expect(depsOf(built.library.gog).launcher).toBe(built.launcher)
  })

  it('no constructor dereferences the map: getters that throw are never read', () => {
    const throwing = new Proxy(
      {},
      {
        get(_target, prop) {
          throw new Error(`constructor read libraryManagers.${String(prop)}`)
        }
      }
    ) as ManagerDeps['libraryManagers']
    const deps = createTestManagerDeps({ libraryManagers: throwing })
    expect(() => new SideloadRouterLibrary(deps)).not.toThrow()
    expect(() => new GogRouterLibrary(deps)).not.toThrow()
    expect(() => new LegendaryRouterLibrary(deps)).not.toThrow()
    expect(() => new NileRouterLibrary(deps)).not.toThrow()
    expect(() => new SteamLibraryManager(deps)).not.toThrow()
  })

  it('a later sibling call resolves through the filled map', () => {
    const built = build()
    const gog = built.library.gog
    expect(depsOf(built.library.legendary).libraryManagers.gog).toBe(gog)
  })
})

describe('createStoreManagers: launch hooks', () => {
  it('no runner has a storeExpired hook: Epic reads its expired flag in Rust (92.3-20, A10)', () => {
    const built = build()
    for (const runner of Object.keys(built.launchHooks) as Runner[]) {
      expect(built.launchHooks[runner]).not.toHaveProperty('storeExpired')
    }
  })
})

// 92.3 WR-09: the source gates and the autoUpdate cases 92.3-20 removed with the sideload/nile arms, rewritten over runners that
// still have TypeScript routers. None of the code they hold was deleted by the phase.
describe('createStoreManagers: nothing is constructed at import (source gate)', () => {
  const read = (rel: string) =>
    stripSourceComments(readFileSync(join(__dirname, rel), 'utf-8'))
  const bootstrap = () =>
    stripSourceComments(
      readFileSync(join(__dirname, '../../sidecar/bootstrap.ts'), 'utf-8')
    )

  it('storeManagers/index.ts has no top-level `new` and exports no table or hook record', () => {
    const src = read('../index.ts')
    expect(src).not.toMatch(/export const (libraryManagerMap|storeLaunchHooks)/)
    // Every `new` sits inside a function body (indented), never at column 0.
    expect(src).not.toMatch(/^(const|let|export const)[^\n]*\bnew\s/m)
    expect(src).toMatch(/export function createStoreManagers/)
  })

  it('storeManagers/index.ts reaches the nile, sideload and GOG TypeScript only through their routers', () => {
    const src = read('../index.ts')
    const importsOf = (store: string) =>
      [
        ...src.matchAll(
          new RegExp(`from 'backend/storeManagers/${store}/([^']+)'`, 'g')
        )
      ].map((match) => match[1] ?? '')
    expect(importsOf('nile')).toEqual(['router/nileRouterLibrary'])
    expect(importsOf('sideload')).toEqual(['router/sideloadRouterLibrary'])
    expect(importsOf('gog')).toEqual(['router/gogRouterLibrary'])
    expect(src).not.toMatch(
      /new (NileLibraryManager|SideloadLibraryManager|GOGLibraryManager)/
    )
  })

  it('the boot starts no TypeScript nile or sideload manager and never calls initAll (92.3-12)', () => {
    const src = bootstrap()
    expect(src).not.toMatch(/storeManagers\/nile\/(library|setup|games|user)/)
    expect(src).not.toMatch(/storeManagers\/sideload\/(library|games)/)
    expect(src).not.toMatch(/initAll\(/)
    // The one nile read the boot starts is the bounded pull of Rust's library into the mirror.
    expect(src).toMatch(/hydrateNileLibraryMirror\(/)
  })

  it("the boot's one monitor goes to the managers only: the launcher holds none, and no second monitor is built (87-63, F1, 88.3-16)", () => {
    const src = read('../index.ts')
    // The marker must be there: `slice` of a missing one would be an empty call body and the negative check below would pass
    // over nothing (WR-10).
    const launcherAt = src.indexOf('createLauncher({')
    expect(launcherAt).toBeGreaterThan(-1)
    const launcherCall = src.slice(launcherAt)
    const launcherEnd = launcherCall.indexOf('})')
    expect(launcherEnd).toBeGreaterThan(0)
    expect(launcherCall.slice(0, launcherEnd)).not.toMatch(/onlineMonitor/)
    const depsAt = src.indexOf('const managerDeps')
    const hooksAt = src.indexOf('const launchHooks')
    expect(depsAt).toBeGreaterThan(-1)
    expect(hooksAt).toBeGreaterThan(depsAt)
    expect(src.slice(depsAt, hooksAt)).toMatch(
      /onlineMonitor: deps\.onlineMonitor/
    )
    // No other value is ever given as a monitor (the type declaration is not a value).
    for (const given of src.match(/onlineMonitor: (?!ManagerDeps)[^\n,]+/g) ??
      []) {
      expect(given).toMatch(/onlineMonitor: deps\.onlineMonitor/)
    }
    expect(src).not.toMatch(/createOnlineMonitor/)
  })

  it('launchrust/launcher.ts keeps no module-level `let`', () => {
    const src = read('../../launchrust/launcher.ts')
    expect(src.split('\n').filter((line) => /^let\s/.test(line))).toEqual([])
    expect(src).toMatch(/export function createLauncher/)
  })
})

describe('createStoreManagers: autoUpdate reaches a queue created later (blocker 1)', () => {
  const gameInfo = {
    title: 'T',
    runner: 'gog',
    install: { install_path: '/g', platform: 'windows' }
  } as unknown as GameInfo
  const fakeGame = (ignore: boolean) =>
    ({
      getSettings: () => Promise.resolve({ ignoreGameUpdates: ignore }),
      getGameInfo: () => gameInfo,
      isGameAvailable: () => Promise.resolve(true)
    }) as unknown as Game
  /** The GOG slot answers `game` for every app: autoUpdate reads only `getGame`. */
  const withGame = (built: Built, game: Game) => {
    ;(built.library as Record<string, unknown>).gog = { getGame: () => game }
  }

  beforeAll(() => {
    initHeadless()
  })

  const scriptedClient = (
    elements: unknown[],
    enqueue: DownloadQueueClient['enqueue']
  ) =>
    ({
      enqueue,
      info: () => Promise.resolve({ elements, finished: [], state: 'idle' })
    }) as unknown as DownloadQueueClient

  it('never calls getQueueClient during construction, then enqueues into the later client', async () => {
    const holder: { client?: DownloadQueueClient } = {}
    const getQueueClient = jest.fn(() => holder.client as DownloadQueueClient)
    const built = build({ getQueueClient })
    expect(getQueueClient).toHaveBeenCalledTimes(0)

    const enqueue = jest.fn().mockResolvedValue(undefined)
    holder.client = scriptedClient([], enqueue)
    withGame(built, fakeGame(false))

    built.autoUpdate('gog', ['g1'])
    await flush()

    expect(getQueueClient).toHaveBeenCalledTimes(1)
    expect(enqueue).toHaveBeenCalledTimes(1)
    const element = enqueue.mock.calls[0]?.[0] as {
      params: { appName: string; unattended?: boolean }
      type: string
    }
    expect(element.params.appName).toBe('g1')
    expect(element.params.unattended).toBe(true)
    expect(element.type).toBe('update')
  })

  it('skips a game already in the queue, so a user-queued update stays attended (74-REVIEW WR-03)', async () => {
    const enqueue = jest.fn().mockResolvedValue(undefined)
    const built = build({
      getQueueClient: () =>
        scriptedClient([{ params: { appName: 'g1', runner: 'gog' } }], enqueue)
    })
    withGame(built, fakeGame(false))
    built.autoUpdate('gog', ['g1'])
    await flush()
    expect(enqueue).not.toHaveBeenCalled()
  })

  it('enqueues nothing when the queue cannot be read', async () => {
    const enqueue = jest.fn()
    const built = build({
      getQueueClient: () =>
        ({
          enqueue,
          info: () => Promise.reject(new Error('unreadable'))
        }) as unknown as DownloadQueueClient
    })
    withGame(built, fakeGame(false))
    built.autoUpdate('gog', ['g1'])
    await flush()
    expect(enqueue).not.toHaveBeenCalled()
  })

  it('never reads the queue for a game that ignores updates', async () => {
    const getQueueClient = jest.fn()
    const built = build({
      getQueueClient: getQueueClient as unknown as () => DownloadQueueClient
    })
    withGame(built, fakeGame(true))
    built.autoUpdate('gog', ['g1'])
    await flush()
    expect(getQueueClient).not.toHaveBeenCalled()
  })
})
