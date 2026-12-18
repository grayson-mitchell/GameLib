/**
 * The scheduled resolvers of the engine and wine services (Phase 87, D-23): each renderer channel makes
 * exactly one typed Rust call and is registered once, here. The shape (consts then one returned call) and the
 * channel each row sends are pinned separately by `engineWineShimSchedule.test.ts`; this file pins the behaviour:
 * which channel, with which arguments, what the renderer gets back, and that a Rust refusal reaches the renderer.
 */
import {
  RUST_WINE_RELEASES_INFO_READY,
  RUST_WINE_TOOL_CALL
} from 'common/types/sidecarTransport'

import { EventEmitter } from 'events'
import { createIpcRegistry, type IpcRegistry } from '../ipcRegistry'
import {
  callTool,
  registerEngineWineResolvers,
  type EngineWineResolverDeps
} from '../engineWineResolvers'

const TOOL_SETTINGS = {
  winePrefix: '/bottle',
  marker: 'resolved-tool-settings'
}

function makeDeps(answer: unknown = true): EngineWineResolverDeps & {
  registry: IpcRegistry
  calls: Array<[string, unknown[]]>
  factsFor: Array<[string, string, { pendingInstall: boolean; tool?: boolean }]>
  /** Every observable effect in order: the Rust calls, the gog library calls and the renderer pushes. */
  log: string[]
  sent: Array<[string, unknown]>
  events: EventEmitter
  gog: { gameInfo: unknown }
} {
  const calls: Array<[string, unknown[]]> = []
  const factsFor: Array<
    [string, string, { pendingInstall: boolean; tool?: boolean }]
  > = []
  const log: string[] = []
  const sent: Array<[string, unknown]> = []
  const events = new EventEmitter()
  const gog = { gameInfo: undefined as unknown }
  const requestRustInvoke = ((channel: string, args: unknown[]) => {
    calls.push([channel, args])
    log.push(`rust:${channel}`)
    return answer instanceof Error
      ? Promise.reject(answer)
      : Promise.resolve(answer)
  }) as unknown as EngineWineResolverDeps['requestRustInvoke']
  const registry = createIpcRegistry()
  return {
    registry,
    ipc: registry,
    requestRustInvoke,
    sendFrontendMessage: ((channel: string, payload: unknown) => {
      sent.push([channel, payload])
      log.push(`push:${channel}`)
    }) as EngineWineResolverDeps['sendFrontendMessage'],
    appRuntime: { events } as unknown as EngineWineResolverDeps['appRuntime'],
    managers: {
      library: {
        gog: {
          checkForOfflineInstallerChanges: (appName: string) => {
            log.push(`gog:check:${appName}`)
            return Promise.resolve()
          },
          getGameInfo: (appName: string) => {
            log.push(`gog:info:${appName}`)
            return gog.gameInfo
          }
        }
      }
    } as unknown as EngineWineResolverDeps['managers'],
    gameCommandFacts: (runner, appName, opts) => {
      factsFor.push([runner, appName, opts])
      return Promise.resolve({
        runner,
        appName,
        settings: TOOL_SETTINGS,
        steamEligible: true,
        isNative: false,
        folderName: 'Game Folder',
        installPath: '/games/Game Folder'
      } as never)
    },
    calls,
    factsFor,
    log,
    sent,
    events,
    gog
  }
}

describe('registerEngineWineResolvers', () => {
  it('registers the one resolver once, as an invoke handle and nothing else', () => {
    const deps = makeDeps(true)
    registerEngineWineResolvers(deps)
    // The DXVK toggles and the Winetricks channels are native (98.1-12), and so are the engine state and the two
    // run-command channels (98.1-13).
    expect([...deps.registry.handlerMap().keys()]).toEqual(['callTool'])
    expect([...deps.registry.listenerMap().keys()]).toEqual([])
  })
})

describe('callTool', () => {
  it('gathers the facts for a tool (not a pending install) and sends the tool and exe with them in one typed call', async () => {
    const deps = makeDeps(null)
    await callTool(deps, {
      tool: 'runExe',
      exe: '/games/Game Folder/setup.exe',
      appName: 'app-1',
      runner: 'gog'
    })
    expect(deps.factsFor).toEqual([
      ['gog', 'app-1', { pendingInstall: false, tool: true }]
    ])
    expect(deps.calls).toEqual([
      [
        RUST_WINE_TOOL_CALL,
        [
          {
            runner: 'gog',
            appName: 'app-1',
            settings: TOOL_SETTINGS,
            steamEligible: true,
            isNative: false,
            folderName: 'Game Folder',
            installPath: '/games/Game Folder',
            tool: 'runExe',
            exe: '/games/Game Folder/setup.exe'
          }
        ]
      ]
    ])
  })

  it("lets Rust's refusal reach the renderer", async () => {
    const deps = makeDeps(new Error('wine_tool_call:bad-args'))
    await expect(
      callTool(deps, { tool: 'winecfg', appName: 'a', runner: 'gog' })
    ).rejects.toThrow('wine_tool_call:bad-args')
  })

  describe('the renderer channel (what runs after the resolver, in the TS order)', () => {
    const invoke = (
      deps: ReturnType<typeof makeDeps>,
      payload: Record<string, unknown>
    ) => {
      registerEngineWineResolvers(deps)
      return deps.registry.getHandler('callTool')?.({} as never, payload)
    }

    it('a GOG game: the Rust call, then the offline-installer check, the library push and the done status', async () => {
      const deps = makeDeps(null)
      deps.gog.gameInfo = { app_name: 'g-1', title: 'A game' }
      const done: unknown[] = []
      deps.events.on('gameStatusUpdate', (payload) => done.push(payload))
      await invoke(deps, { tool: 'winecfg', appName: 'g-1', runner: 'gog' })
      expect(deps.log).toEqual([
        `rust:${RUST_WINE_TOOL_CALL}`,
        'gog:check:g-1',
        'gog:info:g-1',
        'push:pushGameToLibrary',
        'push:gameStatusUpdate'
      ])
      expect(deps.sent).toEqual([
        ['pushGameToLibrary', { app_name: 'g-1', title: 'A game' }],
        ['gameStatusUpdate', { appName: 'g-1', runner: 'gog', status: 'done' }]
      ])
      expect(done).toEqual([{ appName: 'g-1', runner: 'gog', status: 'done' }])
    })

    it('a GOG game with no library entry pushes no game, but still the done status', async () => {
      const deps = makeDeps(null)
      deps.gog.gameInfo = undefined
      await invoke(deps, { tool: 'winecfg', appName: 'g-2', runner: 'gog' })
      expect(deps.log).toEqual([
        `rust:${RUST_WINE_TOOL_CALL}`,
        'gog:check:g-2',
        'gog:info:g-2',
        'push:gameStatusUpdate'
      ])
    })

    it('any other store skips the GOG work and ends with the done status', async () => {
      const deps = makeDeps(null)
      await invoke(deps, {
        tool: 'runExe',
        exe: '/x/setup.exe',
        appName: 'l-1',
        runner: 'legendary'
      })
      expect(deps.log).toEqual([
        `rust:${RUST_WINE_TOOL_CALL}`,
        'push:gameStatusUpdate'
      ])
      expect(deps.sent).toEqual([
        [
          'gameStatusUpdate',
          { appName: 'l-1', runner: 'legendary', status: 'done' }
        ]
      ])
    })

    it('a rejected Rust call reaches the renderer and runs none of the glue (the TS threw before it too)', async () => {
      const deps = makeDeps(new Error('wine_tool_call:bad-command-parts'))
      await expect(
        invoke(deps, { tool: 'winecfg', appName: 'g-3', runner: 'gog' })
      ).rejects.toThrow('wine_tool_call:bad-command-parts')
      expect(deps.log).toEqual([`rust:${RUST_WINE_TOOL_CALL}`])
      expect(deps.sent).toEqual([])
    })

    it('answers nothing to the renderer (callTool is void)', async () => {
      const deps = makeDeps({ unexpected: 'rust-answer' })
      expect(
        await invoke(deps, {
          tool: 'winecfg',
          appName: 'l-2',
          runner: 'legendary'
        })
      ).toBeUndefined()
    })
  })
})

// The wine releases check used to live beside the wine tools handles; its listener is registered once, here.
describe('the releasesInfoReady listener', () => {
  it('sends the releases to the Rust check once per event', () => {
    const deps = makeDeps(null)
    registerEngineWineResolvers(deps)
    const info = { wine: [{ version: 'wine-9' }] }
    deps.events.emit('releasesInfoReady', info)
    expect(deps.calls).toEqual([[RUST_WINE_RELEASES_INFO_READY, [info]]])
    expect(deps.events.listenerCount('releasesInfoReady')).toBe(1)
  })

  it('logs a rejected check and never raises an unhandled rejection', async () => {
    const deps = makeDeps(new Error('wine_releases_info_ready:not-ready'))
    registerEngineWineResolvers(deps)
    expect(() => deps.events.emit('releasesInfoReady', {})).not.toThrow()
    await new Promise((resolve) => setImmediate(resolve))
  })
})
