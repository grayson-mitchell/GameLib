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
import type { ManagerDeps } from 'backend/services/types'
import { stripSourceComments } from 'backend/testUtils/stripSourceComments'
import {
  createTestManagerDeps,
  createTestServices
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
