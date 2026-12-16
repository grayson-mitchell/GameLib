/**
 * 66.1-23 (D-02 / MH-2): the five library managers and the launcher are built once per boot by
 * createStoreManagers(deps); importing storeManagers/index.ts constructs nothing. Zero jest.mock:
 * every collaborator is a createTestServices piece, a scripted runner or a real runner on a fake
 * HOME.
 */
import { readFileSync } from 'fs'
import { join } from 'path'

import { initHeadless } from 'backend/logger'
import type { DownloadQueue } from 'backend/downloadmanager/downloadqueue'
import type { ManagerDeps, Stores } from 'backend/services/types'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import {
  createTestManagerDeps,
  createTestServices,
  createTestStores
} from 'backend/testUtils/testServices'
import type { GameInfo, Runner } from 'common/types'
import type { Game } from 'common/types/game_manager'
import { registerLaunchManagerHooks } from 'backend/launchrust/runner'
import { createIpcRegistry } from 'backend/sidecar/ipcRegistry'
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
    getDownloadQueue: () => fakes.downloadQueue,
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
    signIn: fakes.signInProbe,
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
    expect(typeof built.launcher.prepareLaunch).toBe('function')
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

describe('createStoreManagers: launch hooks read the injected stores', () => {
  it('legendary storeExpired is true when deps.stores.legendary says expired', () => {
    const legendaryStores = {
      legendaryConfigStore: {
        get_nodefault: (key: string) => key === 'expired'
      }
    } as unknown as Stores['legendary']
    const built = build({
      stores: createTestStores({ legendary: legendaryStores })
    })
    expect(built.launchHooks.legendary.storeExpired?.()).toBe(true)
  })

  it('not expired answers false', () => {
    const legendaryStores = {
      legendaryConfigStore: { get_nodefault: () => false }
    } as unknown as Stores['legendary']
    const built = build({
      stores: createTestStores({ legendary: legendaryStores })
    })
    expect(built.launchHooks.legendary.storeExpired?.()).toBe(false)
  })
})

describe('createStoreManagers: the GOG launch hooks are Rust (92.1-12)', () => {
  beforeAll(() => {
    initHeadless()
  })

  it('the launch hooks have no gog member: setup and presence are Rust funnel work, routed to GogHooks (92.1-08, 92.1-10)', () => {
    const built: Built = build()
    expect(Object.keys(built.launchHooks.gog)).toEqual([])
    // Every other runner still has its entry, so the table is whole.
    expect(Object.keys(built.launchHooks).sort()).toEqual([...RUNNERS].sort())
  })

  it('a launchManagerCall for runner gog that reaches the sidecar anyway is refused at presence and answers the fixed false for the wine write-back, running no TypeScript hook', async () => {
    const built: Built = build()
    const fakes = createTestServices()
    const ipc = createIpcRegistry()
    registerLaunchManagerHooks(ipc, {
      libraryManagers: built.library,
      launchHooks: built.launchHooks,
      config: fakes.config,
      gameConfigs: fakes.gameConfigs,
      stores: fakes.stores,
      isCLINoGui: false
    })
    const call = (...args: unknown[]) =>
      (ipc.getHandler('launchManagerCall') as (...a: unknown[]) => unknown)(
        undefined,
        ...args
      )
    // 92.3-18: GOG's presence is Rust's, so the sidecar's schema refuses it (the fixed text, naming the op only).
    await expect(
      call('set_presence', { runner: 'gog', appName: 'some-app' })
    ).rejects.toThrow('launchManagerCall: bad arguments for set_presence')
    await expect(call('clear_presence', { runner: 'gog' })).rejects.toThrow(
      'launchManagerCall: bad arguments for clear_presence'
    )
    // The wine write-back stays open to every runner and has no member in the table to ask.
    await expect(
      call('persist_bottle_wine_version', {
        runner: 'gog',
        appName: 'some-app',
        wine: { bin: '/w/bin/wine', name: 'Wine-Test', type: 'wine' }
      })
    ).resolves.toBe(false)
  })
})

describe('createStoreManagers: nothing is constructed at import (source gate)', () => {
  const read = (rel: string) =>
    stripSourceComments(readFileSync(join(__dirname, rel), 'utf-8'))

  it('storeManagers/index.ts has no top-level `new` and exports no table or hook record', () => {
    const src = read('../index.ts')
    expect(src).not.toMatch(/export const (libraryManagerMap|storeLaunchHooks)/)
    // Every `new` sits inside a function body (indented), never at column 0.
    expect(src).not.toMatch(/^(const|let|export const)[^\n]*\bnew\s/m)
    expect(src).toMatch(/export function createStoreManagers/)
  })

  it('storeManagers/index.ts reaches the nile TypeScript only through the router; nileSetup and the TS manager are not imported (92.3-12)', () => {
    const src = read('../index.ts')
    const nileImports = [
      ...src.matchAll(/from 'backend\/storeManagers\/nile\/([^']+)'/g)
    ].map((match) => match[1] ?? '')
    expect(nileImports).toEqual(['router/nileRouterLibrary'])
    expect(src).not.toMatch(/new NileLibraryManager/)
    expect(src).not.toMatch(/nileSetup/)
  })

  it('storeManagers/index.ts reaches the sideload TypeScript only through the router (92.3-12)', () => {
    const src = read('../index.ts')
    const sideloadImports = [
      ...src.matchAll(/from 'backend\/storeManagers\/sideload\/([^']+)'/g)
    ].map((match) => match[1] ?? '')
    expect(sideloadImports).toEqual(['router/sideloadRouterLibrary'])
    expect(src).not.toMatch(/new SideloadLibraryManager/)
  })

  it('the boot sequence starts no TypeScript sideload manager: bootstrap.ts imports nothing from storeManagers/sideload/library or games (92.3-12)', () => {
    const src = readFileSync(
      join(__dirname, '../../sidecar/bootstrap.ts'),
      'utf-8'
    )
    expect(src).not.toMatch(/storeManagers\/sideload\/(library|games)/)
  })

  it('the boot sequence starts no TypeScript nile library load or refresh: bootstrap.ts imports neither the TS manager nor its setup and never calls initAll (92.3-12)', () => {
    const src = readFileSync(
      join(__dirname, '../../sidecar/bootstrap.ts'),
      'utf-8'
    )
    expect(src).not.toMatch(/storeManagers\/nile\/(library|setup|games|user)/)
    expect(src).not.toMatch(/initAll\(/)
    // The one nile read the boot starts is the bounded pull of Rust's library into the mirror.
    expect(src).toMatch(/hydrateNileLibraryMirror\(/)
  })

  it('storeManagers/index.ts reaches the GOG TypeScript only through the router and the mirror (92.1-12)', () => {
    const src = read('../index.ts')
    const gogImports = [
      ...src.matchAll(/from 'backend\/storeManagers\/gog\/([^']+)'/g)
    ].map((match) => match[1] ?? '')
    // The router is the manager. The launch hooks' `gog/setup` and `gog/presence` bodies were shown dead and removed in 92.1-12.
    const allowed = ['router/', 'mirror/']
    const stray = gogImports.filter(
      (path) => !allowed.some((ok) => path === ok || path.startsWith(ok))
    )
    expect(stray).toEqual([])
    // The manager class itself, the user module and the games module are never constructed or imported here.
    expect(gogImports).not.toContain('library')
    expect(gogImports).not.toContain('user')
    expect(gogImports).not.toContain('games')
    expect(gogImports).toContain('router/gogRouterLibrary')
    expect(src).not.toMatch(/new GOGLibraryManager/)
  })

  it("the boot's one monitor goes to the managers only: the launcher holds none, and no second monitor is built (87-63, F1, 88.3-16)", () => {
    const src = read('../index.ts')
    // The launcher's offline answer for the engine step was the TS funnel's; every Play now runs in the Rust funnel, which reads
    // connectivity itself, so the launcher is given no monitor. The connectivity log lines the monitor writes must still come from
    // one object: a second monitor would keep a status of its own that no log line reports.
    // The marker must be there: `slice(-1)` of a missing one would be an empty call body and the negative check below
    // would pass over nothing (WR-10).
    const launcherAt = src.indexOf('createLauncher({')
    expect(launcherAt).toBeGreaterThan(-1)
    const launcherCall = src.slice(launcherAt)
    const launcherEnd = launcherCall.indexOf('})')
    expect(launcherEnd).toBeGreaterThan(0)
    expect(launcherCall.slice(0, launcherEnd)).not.toMatch(/onlineMonitor/)
    const managerDeps = src.slice(
      src.indexOf('const managerDeps'),
      src.indexOf('const launchHooks')
    )
    expect(managerDeps).toMatch(/onlineMonitor: deps\.onlineMonitor/)
    // No other value is ever given as a monitor (the type declaration is not a value).
    for (const given of src.match(/onlineMonitor: (?!ManagerDeps)[^\n,]+/g) ??
      []) {
      expect(given).toMatch(/onlineMonitor: deps\.onlineMonitor/)
    }
    expect(src).not.toMatch(/createOnlineMonitor/)
  })

  it('launchrust/launcher.ts keeps no module-level `let` (the power blocker lives in the factory closure)', () => {
    const src = read('../../launchrust/launcher.ts')
    const topLevelLets = src.split('\n').filter((line) => /^let\s/.test(line))
    // The two legacy command functions keep theirs until plan 24 deletes them.
    expect(topLevelLets.some((line) => /powerDisplayId/.test(line))).toBe(false)
    expect(src).toMatch(/export function createLauncher/)
  })
})

describe('createStoreManagers: autoUpdate reaches a queue created later (blocker 1)', () => {
  const gameInfo = {
    title: 'T',
    runner: 'sideload',
    install: { install_path: '/g', platform: 'windows' }
  } as unknown as GameInfo
  const fakeGame = (ignore: boolean) =>
    ({
      getSettings: async () => ({ ignoreGameUpdates: ignore }),
      getGameInfo: () => gameInfo,
      isGameAvailable: async () => true
    }) as unknown as Game

  it('never calls getDownloadQueue during construction, then enqueues into the later queue', async () => {
    const holder: {
      q?: Pick<DownloadQueue, 'addToQueue' | 'getQueueInformation'>
    } = {}
    const getDownloadQueue = jest.fn(() => holder.q as DownloadQueue)
    const built = build({ getDownloadQueue })
    expect(getDownloadQueue).toHaveBeenCalledTimes(0)

    const addToQueue = jest.fn().mockResolvedValue(undefined)
    holder.q = {
      addToQueue,
      getQueueInformation: () => ({ elements: [] }) as never
    }
    ;(built.library as Record<string, unknown>).sideload = {
      getGame: () => fakeGame(false)
    }

    built.autoUpdate('sideload', ['g1'])
    await flush()

    expect(getDownloadQueue).toHaveBeenCalledTimes(1)
    expect(addToQueue).toHaveBeenCalledTimes(1)
    const element = addToQueue.mock.calls[0]?.[0] as {
      params: { appName: string; unattended?: boolean }
      type: string
    }
    expect(element.params.appName).toBe('g1')
    expect(element.params.unattended).toBe(true)
    expect(element.type).toBe('update')
  })

  it('skips a game already in the queue, so a user-queued update stays attended (WR-03)', async () => {
    const addToQueue = jest.fn().mockResolvedValue(undefined)
    const built = build({
      getDownloadQueue: () =>
        ({
          addToQueue,
          getQueueInformation: () => ({
            elements: [{ params: { appName: 'g1', runner: 'sideload' } }]
          })
        }) as unknown as DownloadQueue
    })
    ;(built.library as Record<string, unknown>).sideload = {
      getGame: () => fakeGame(false)
    }
    built.autoUpdate('sideload', ['g1'])
    await flush()
    expect(addToQueue).not.toHaveBeenCalled()
  })

  it('never reads the queue for a game that ignores updates', async () => {
    const getDownloadQueue = jest.fn()
    const built = build({
      getDownloadQueue: getDownloadQueue as unknown as () => DownloadQueue
    })
    ;(built.library as Record<string, unknown>).sideload = {
      getGame: () => fakeGame(true)
    }
    built.autoUpdate('sideload', ['g1'])
    await flush()
    expect(getDownloadQueue).not.toHaveBeenCalled()
  })
})

describe('createStoreManagers: spawn and stop share one runner registry (checker warning 2, 88.2-22)', () => {
  it('the legendary stop path ends the Rust run with the spawn filter (88.2-22) and the nile router stops through the nile ops (92.3-12)', async () => {
    const sent: Array<[string, unknown[]]> = []
    const built = build({
      requestRustInvoke: ((channel: string, args: unknown[]) => {
        sent.push([channel, args])
        return Promise.resolve(1)
      }) as unknown as ManagerDeps['requestRustInvoke']
    })

    await built.library.legendary.getGame('app-l').stop(false)
    await built.library.nile.getGame('app-n').stop(false)

    expect(sent).toEqual([
      ['launch_tracked_kill', [{ runner: 'legendary', key: 'app-l' }]],
      // 92.3-12: the nile router ends the run in Rust: `nile_stop` (an install, update or repair under the app name) and then
      // `nile_stop_game` (the tracked game run, and with `stopWine` its wine server), instead of the TS manager's own kill.
      ['nile_stop', ['app-n']],
      ['nile_stop_game', ['app-n', false]]
    ])
  })

  it('the sideload router stops through one Rust call: it kills no child and shuts no wine itself (92.3-12)', async () => {
    const sent: Array<[string, unknown[]]> = []
    const spawnAsync = jest.fn(() =>
      Promise.resolve({ code: 0, stdout: '', stderr: '' })
    )
    const built = build({
      spawnAsync,
      requestRustInvoke: ((channel: string, args: unknown[]) => {
        sent.push([channel, args])
        return Promise.resolve(1)
      }) as unknown as ManagerDeps['requestRustInvoke']
    })

    await built.library.sideload.getGame('app-s').stop()

    // `sideload_stop` ends the sideload and wine children under the id in Rust (92.3-03); the TS stop spawned `wineserver -k` itself.
    expect(sent).toEqual([['sideload_stop', ['app-s']]])
    expect(spawnAsync).not.toHaveBeenCalled()
  })
})
