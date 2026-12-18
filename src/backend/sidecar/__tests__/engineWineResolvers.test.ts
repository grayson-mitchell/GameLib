/**
 * The scheduled resolvers of the engine and wine services (Phase 87, D-23): each renderer channel makes
 * exactly one typed Rust call and is registered once, here. The shape (consts then one returned call) and the
 * channel each row sends are pinned separately by `engineWineShimSchedule.test.ts`; this file pins the behaviour:
 * which channel, with which arguments, what the renderer gets back, and that a Rust refusal reaches the renderer.
 */
import {
  RUST_ENGINE_STATE_GET,
  RUST_WINE_RELEASES_INFO_READY,
  RUST_WINE_RUN_COMMAND,
  RUST_WINE_RUN_COMMAND_FOR_GAME,
  RUST_WINE_TOOL_CALL
} from 'common/types/sidecarTransport'
import { defined } from 'backend/testUtils/indexed'

import { EventEmitter } from 'events'
import { createIpcRegistry, type IpcRegistry } from '../ipcRegistry'
import {
  callTool,
  getEngineState,
  registerEngineWineResolvers,
  runWineCommand,
  runWineCommandForGame,
  type EngineWineResolverDeps
} from '../engineWineResolvers'

const GLOBAL_SETTINGS = { winePrefix: '/global/prefix', enableEsync: false }
const STEAM_FACTS = {
  bottle: 'steam-220',
  overrideEligible: true,
  overlayEligible: true,
  wineToolsEligible: true,
  prefixKind: 'bottle' as const,
  perGameBottleName: 'steam-220'
}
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
  /** The game a library lookup answers, or the error it throws; every lookup is logged in `lookups`. */
  library: { game: unknown; error?: Error }
  lookups: Array<[string, string]>
  steamFactsFor: string[]
} {
  const calls: Array<[string, unknown[]]> = []
  const factsFor: Array<
    [string, string, { pendingInstall: boolean; tool?: boolean }]
  > = []
  const log: string[] = []
  const sent: Array<[string, unknown]> = []
  const events = new EventEmitter()
  const gog = { gameInfo: undefined as unknown }
  const library: { game: unknown; error?: Error } = {
    game: { isNative: () => false, getGameInfo: () => ({ install: {} }) }
  }
  const lookups: Array<[string, string]> = []
  const steamFactsFor: string[] = []
  const lookupFor = (runner: string) => (appName: string) => {
    lookups.push([runner, appName])
    if (library.error) throw library.error
    return library.game
  }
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
    config: { getSettings: () => GLOBAL_SETTINGS as never },
    sendFrontendMessage: ((channel: string, payload: unknown) => {
      sent.push([channel, payload])
      log.push(`push:${channel}`)
    }) as EngineWineResolverDeps['sendFrontendMessage'],
    appRuntime: { events } as unknown as EngineWineResolverDeps['appRuntime'],
    steamEngineStateFacts: (appId: string) => {
      steamFactsFor.push(appId)
      return Promise.resolve(STEAM_FACTS)
    },
    managers: {
      library: {
        legendary: { getGame: lookupFor('legendary') },
        gog: {
          getGame: lookupFor('gog'),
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
    gog,
    library,
    lookups,
    steamFactsFor
  }
}

describe('registerEngineWineResolvers', () => {
  it('registers the four resolvers once each, as invoke handles and nothing else', () => {
    const deps = makeDeps(true)
    registerEngineWineResolvers(deps)
    // The DXVK toggles and the Winetricks channels are native (98.1-12): a channel has one owner (D-06).
    expect([...deps.registry.handlerMap().keys()].sort()).toEqual(
      [
        'runWineCommandForGame',
        'runWineCommand',
        'callTool',
        'getEngineState'
      ].sort()
    )
    expect([...deps.registry.listenerMap().keys()]).toEqual([])
  })
})

// 87-36 (D-23): the wine command on a game. The resolver gathers the facts only TypeScript holds (`gameCommandFacts`),
// then makes the one typed call; every guard is Rust's, so the resolver never judges the command.
describe('runWineCommandForGame', () => {
  const FACTS = {
    runner: 'gog',
    appName: 'app-1',
    settings: TOOL_SETTINGS,
    steamEligible: true,
    isNative: false,
    folderName: 'Game Folder',
    installPath: '/games/Game Folder'
  }

  it('gathers the facts for a game and sends them with the command in one typed call', async () => {
    const deps = makeDeps({ stdout: 'out', stderr: '', code: 0 })
    const result = await runWineCommandForGame(deps, {
      runner: 'gog',
      appName: 'app-1',
      commandParts: ['/games/Game Folder/fix.exe'],
      wait: true,
      protonVerb: 'run'
    })
    expect(result).toEqual({ stdout: 'out', stderr: '', code: 0 })
    expect(deps.factsFor).toEqual([['gog', 'app-1', { pendingInstall: false }]])
    expect(deps.calls).toEqual([
      [
        RUST_WINE_RUN_COMMAND_FOR_GAME,
        [
          {
            ...FACTS,
            pendingInstall: undefined,
            commandParts: ['/games/Game Folder/fix.exe'],
            wait: true,
            protonVerb: 'run',
            startFolder: undefined
          }
        ]
      ]
    ])
  })

  it('sends the commandParts exactly as they came, so the Rust shape guard (not this resolver) judges them', async () => {
    const deps = makeDeps({ stdout: '', stderr: '' })
    for (const commandParts of ['winecfg', [], null, [1], ["it's a path"]]) {
      deps.calls.length = 0
      await runWineCommandForGame(deps, {
        runner: 'gog',
        appName: 'app-1',
        commandParts
      })
      const request = deps.calls[0]?.[1][0] as { commandParts: unknown }
      expect(request.commandParts).toBe(commandParts)
    }
  })

  it('asks for a pending install and passes the caller wait through for it', async () => {
    const deps = makeDeps({ stdout: '', stderr: '' })
    await runWineCommandForGame(deps, {
      runner: 'sideload',
      appName: 'a-2',
      commandParts: ['setup.exe'],
      wait: true,
      pendingInstall: true
    })
    expect(deps.factsFor).toEqual([
      ['sideload', 'a-2', { pendingInstall: true }]
    ])
    expect(deps.calls[0]?.[1][0]).toMatchObject({
      pendingInstall: true,
      wait: true
    })
  })

  it("lets Rust's refusal reach the caller instead of swallowing it", async () => {
    const deps = makeDeps(
      new Error('wine_run_command_for_game:bad-command-parts')
    )
    await expect(
      runWineCommandForGame(deps, {
        runner: 'gog',
        appName: 'app-1',
        commandParts: 'nope'
      })
    ).rejects.toThrow('wine_run_command_for_game:bad-command-parts')
  })

  it('lets a facts failure reach the caller and makes no Rust call', async () => {
    const deps = makeDeps(true)
    deps.gameCommandFacts = () => Promise.reject(new Error('no such game'))
    await expect(
      runWineCommandForGame(deps, {
        runner: 'gog',
        appName: 'missing',
        commandParts: ['winecfg']
      })
    ).rejects.toThrow('no such game')
    expect(deps.calls).toEqual([])
  })

  describe('the renderer channel', () => {
    it('runs the renderer command with wait false and runinprefix, whatever wait the renderer sent', async () => {
      const deps = makeDeps({ stdout: '', stderr: '' })
      registerEngineWineResolvers(deps)
      await deps.registry.getHandler('runWineCommandForGame')?.({} as never, {
        appName: 'app-1',
        runner: 'gog',
        commandParts: ["C:\\Games\\It's here\\a b.exe", '-x'],
        wait: true
      })
      expect(deps.calls[0]?.[1][0]).toMatchObject({
        runner: 'gog',
        appName: 'app-1',
        pendingInstall: false,
        wait: false,
        protonVerb: 'runinprefix',
        commandParts: ["C:\\Games\\It's here\\a b.exe", '-x']
      })
    })

    it('carries the wait only for a pending install, which is sideload only in Rust', async () => {
      const deps = makeDeps({ stdout: '', stderr: '' })
      registerEngineWineResolvers(deps)
      await deps.registry.getHandler('runWineCommandForGame')?.({} as never, {
        appName: 'a-2',
        runner: 'sideload',
        commandParts: ['setup.exe'],
        wait: true,
        pendingInstall: true
      })
      expect(deps.factsFor).toEqual([
        ['sideload', 'a-2', { pendingInstall: true }]
      ])
      expect(deps.calls[0]?.[1][0]).toMatchObject({
        pendingInstall: true,
        wait: true
      })
    })

    it('treats a non-boolean pendingInstall and wait as absent', async () => {
      const deps = makeDeps({ stdout: '', stderr: '' })
      registerEngineWineResolvers(deps)
      await deps.registry.getHandler('runWineCommandForGame')?.({} as never, {
        appName: 'app-1',
        runner: 'gog',
        commandParts: ['winecfg'],
        wait: 'true',
        pendingInstall: 'true'
      })
      expect(deps.calls[0]?.[1][0]).toMatchObject({
        pendingInstall: false,
        wait: false
      })
    })
  })
})

// 87-36 (D-23): `runWineCommand` spreads the global settings under the caller's `gameSettings` and sends the command
// in one typed call; the Rust op judges the command, so the resolver never re-shapes anything else.
describe('runWineCommand', () => {
  it('fills absent gameSettings keys from the global settings, the payload keys winning', async () => {
    const deps = makeDeps({ stdout: 'out', stderr: '', code: 0 })
    const result = await runWineCommand(deps, {
      commandParts: ['winecfg'],
      wait: true,
      gameSettings: { winePrefix: '/game/prefix' } as never
    })
    expect(result).toEqual({ stdout: 'out', stderr: '', code: 0 })
    expect(deps.calls).toEqual([
      [
        RUST_WINE_RUN_COMMAND,
        [
          {
            commandParts: ['winecfg'],
            wait: true,
            gameSettings: { enableEsync: false, winePrefix: '/game/prefix' }
          }
        ]
      ]
    ])
  })

  it('sends a command with no gameSettings exactly as it came', async () => {
    const deps = makeDeps({ stdout: '', stderr: '' })
    const command = { commandParts: ['wineboot', '-u'], wait: false }
    await runWineCommand(deps, command)
    expect(deps.calls[0]?.[0]).toBe(RUST_WINE_RUN_COMMAND)
    expect(deps.calls[0]?.[1][0]).toBe(command)
  })

  it("lets Rust's refusal reach the renderer", async () => {
    const deps = makeDeps(new Error('wine_run_command:bad-args'))
    await expect(
      runWineCommand(deps, { commandParts: ['winecfg'] })
    ).rejects.toThrow('wine_run_command:bad-args')
  })

  it('is registered once as the runWineCommand handle, carrying the renderer argument', async () => {
    const deps = makeDeps({ stdout: '', stderr: '' })
    registerEngineWineResolvers(deps)
    await deps.registry.getHandler('runWineCommand')?.({} as never, {
      commandParts: ['winecfg'],
      gameSettings: {}
    })
    expect(deps.calls[0]?.[1][0]).toEqual({
      commandParts: ['winecfg'],
      gameSettings: GLOBAL_SETTINGS
    })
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
describe('getEngineState', () => {
  const ask = (deps: ReturnType<typeof makeDeps>, arg: unknown) =>
    getEngineState(deps, arg)

  it('sends a non-Steam Windows game as its identity alone, so Rust derives the facts from the stored settings', async () => {
    const answer = { kind: 'state' }
    const deps = makeDeps(answer)
    expect(await ask(deps, { runner: 'legendary', appName: 'abc' })).toBe(
      answer
    )
    expect(deps.calls).toEqual([
      [
        RUST_ENGINE_STATE_GET,
        [{ identity: { runner: 'legendary', appName: 'abc' } }]
      ]
    ])
    expect(deps.lookups).toEqual([['legendary', 'abc']])
    expect(deps.steamFactsFor).toEqual([])
  })

  it('sends a bottle-runtime title with the facts the Steam adapter gathered, and never looks the game up', async () => {
    const deps = makeDeps(null)
    expect(await ask(deps, { runner: 'steam', appName: '220' })).toBeNull()
    expect(deps.calls).toEqual([
      [
        RUST_ENGINE_STATE_GET,
        [
          {
            identity: { runner: 'steam', appName: '220' },
            facts: STEAM_FACTS
          }
        ]
      ]
    ])
    expect(deps.steamFactsFor).toEqual(['220'])
    expect(deps.lookups).toEqual([])
  })

  it.each([
    ['null', null],
    ['a string', 'x'],
    ['an empty object', {}],
    ['a numeric runner', { runner: 5, appName: 'a' }],
    ['a numeric app name', { runner: 'legendary', appName: 5 }],
    ['an unknown runner', { runner: 'nope', appName: 'a' }],
    ['a path-shaped app name', { runner: 'legendary', appName: '../x' }],
    [
      'a Steam id that is not digits',
      { runner: 'steam', appName: 'notanumber' }
    ]
  ])(
    'sends a null identity for %s, with no game lookup and no Steam facts',
    async (_name, bad) => {
      const deps = makeDeps(null)
      expect(await ask(deps, bad)).toBeNull()
      expect(deps.calls).toEqual([
        [RUST_ENGINE_STATE_GET, [{ identity: null }]]
      ])
      expect(deps.lookups).toEqual([])
      expect(deps.steamFactsFor).toEqual([])
    }
  )

  it.each([
    ['a native game', { isNative: () => true, getGameInfo: () => ({}) }],
    [
      'a Browser install',
      {
        isNative: () => false,
        getGameInfo: () => ({ install: { platform: 'Browser' } })
      }
    ]
  ])('sends a null identity for %s', async (_name, game) => {
    const deps = makeDeps(null)
    deps.library.game = game
    await ask(deps, { runner: 'gog', appName: 'abc' })
    expect(deps.calls).toEqual([[RUST_ENGINE_STATE_GET, [{ identity: null }]]])
    expect(deps.lookups).toEqual([['gog', 'abc']])
  })

  it('sends a null identity when the library lookup throws', async () => {
    const deps = makeDeps(null)
    deps.library.error = new Error('boom')
    await ask(deps, { runner: 'gog', appName: 'abc' })
    expect(deps.calls).toEqual([[RUST_ENGINE_STATE_GET, [{ identity: null }]]])
  })

  it('lets a Rust refusal reach the renderer', async () => {
    const deps = makeDeps(new Error('engine_state_get:failed'))
    await expect(
      ask(deps, { runner: 'legendary', appName: 'abc' })
    ).rejects.toThrow('engine_state_get:failed')
  })

  it('is registered once as the getEngineState handle, carrying the renderer argument uncast', async () => {
    const deps = makeDeps({ kind: 'state' })
    registerEngineWineResolvers(deps)
    const handler = defined(
      deps.registry.handlerMap().get('getEngineState'),
      'getEngineState handle'
    )
    expect(
      await handler(undefined, { runner: 'legendary', appName: 'abc' })
    ).toEqual({ kind: 'state' })
    expect(deps.calls).toEqual([
      [
        RUST_ENGINE_STATE_GET,
        [{ identity: { runner: 'legendary', appName: 'abc' } }]
      ]
    ])
  })
})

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
