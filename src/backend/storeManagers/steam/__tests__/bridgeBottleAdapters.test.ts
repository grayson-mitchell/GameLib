/**
 * The stop family's adapter contract (96.1-08, D-03): `stopPerGameBridgeBottle`, `killBridgeBottleWineServer`,
 * `endPerGameBridgeBottleSession` and `endPerGameBridgeBottleSessionWith` keep their names and signatures for their callers
 * and are thin adapters over `steambridge_bottle_stop`: each builds `bridgeBottleFacts(deps, appId)`, sends exactly one
 * request and maps the reply, failing soft. The behaviour behind the channel (the guard, the wineserver choice, the reap)
 * is Rust's and is held by the `bottle_lifecycle` goldens `golden_bottle_lifecycle.rs` replays, not asserted here.
 */
import { RUST_STEAMBRIDGE_BOTTLE_STOP } from 'common/types/sidecarTransport'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { logWarning } from 'backend/logger'
import type { NonCrossoverSelection } from 'common/types/engine'
import {
  bridgeBottleFacts,
  endPerGameBridgeBottleSession,
  endPerGameBridgeBottleSessionWith,
  killBridgeBottleWineServer,
  stopPerGameBridgeBottle,
  type BottleLifecycleDeps
} from '../bridgeBottleLifecycle'

jest.mock('backend/logger', () => ({
  getRunnerLogWriter: jest.fn().mockReturnValue({}),
  logError: jest.fn(),
  logInfo: jest.fn(),
  logWarning: jest.fn(),
  LogPrefix: { Steam: 'Steam' }
}))

const APP = '206060'
const CX_HINT = ['/cx/bin']

interface Call {
  channel: string
  args: unknown[]
}

interface DepsOptions {
  stored?: string
  shared?: string
  drmBinDir?: string
  hintWineBins?: string[]
  answer?: (call: Call) => unknown
}

/** The lifecycle deps over a recording transport: nothing else can spawn, so a stray spawn would throw. */
function adapterDeps(options: DepsOptions = {}) {
  const calls: Call[] = []
  const deps = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      const call = { channel, args }
      calls.push(call)
      return Promise.resolve(options.answer?.(call))
    },
    config: {
      getSettings: () => ({ wineCrossoverBottle: options.shared })
    },
    steamBottle: {
      configStore: () => ({
        get_nodefault: (key: string) =>
          key === 'bottleName' ? options.stored : undefined
      }),
      persistedWineBins: () => options.hintWineBins ?? CX_HINT
    },
    steamLaunchRuntime: {
      drmRunners: {
        getDrmBridgeRunner: (appId: string) =>
          options.drmBinDir && appId === APP ? { kind: 'drm' } : undefined,
        drmRunnerBinDir: () => options.drmBinDir
      }
    }
  } as unknown as BottleLifecycleDeps
  return { deps, calls }
}

/** The one object the first recorded call carried. */
const sentArgs = (calls: Call[]) => calls[0]?.args[0] as { facts: unknown }

const PINNED: NonCrossoverSelection = {
  kind: 'pinned',
  pinId: 'pin-1',
  reason: 'cx-missing',
  wineBin: '/pins/bin/wine',
  wineserverBin: '/pins/bin/wineserver',
  label: 'Pinned Wine',
  version: '9.0',
  dxvk: { dir: '/pins/dxvk', version: '2.4' }
}

afterEach(() => {
  engineSelectionView.reset()
})

describe('stopPerGameBridgeBottle (adapter over steambridge_bottle_stop)', () => {
  test('sends exactly one stop request with the facts, and nothing else', async () => {
    const { deps, calls } = adapterDeps({
      stored: ' GameLibSteamBridge-1 ',
      shared: 'Shared',
      answer: () => ({ status: 'stopped' })
    })

    const result = await stopPerGameBridgeBottle(deps, APP)

    expect(result).toEqual({ status: 'stopped' })
    expect(calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_BOTTLE_STOP,
        args: [
          { appId: APP, mode: 'stop', facts: bridgeBottleFacts(deps, APP) }
        ]
      }
    ])
    expect(calls[0]?.channel.startsWith('engine_')).toBe(false)
  })

  test('the facts carry the protected names, the DRM runner dir, the registered wineserver and the hint bins', async () => {
    engineSelectionView.apply(APP, PINNED)
    const { deps, calls } = adapterDeps({
      stored: 'GameLibSteamBridge-1',
      shared: 'Shared',
      drmBinDir: '/drm/bin',
      hintWineBins: ['/a', '/b'],
      answer: () => ({ status: 'stopped' })
    })

    await stopPerGameBridgeBottle(deps, APP)

    expect(sentArgs(calls).facts).toEqual({
      protectedNames: ['GameLibSteamBridge-1', 'Shared'],
      drmRunnerBinDir: '/drm/bin',
      registeredWineserverBin: '/pins/bin/wineserver',
      hintWineBins: ['/a', '/b']
    })
  })

  test('edge (empty): no registered engine, no DRM runner and no protected names send null, null and []', async () => {
    const { deps, calls } = adapterDeps({
      hintWineBins: [],
      answer: () => ({ status: 'absent' })
    })

    expect(await stopPerGameBridgeBottle(deps, APP)).toEqual({
      status: 'absent'
    })

    expect(sentArgs(calls).facts).toEqual({
      protectedNames: [],
      drmRunnerBinDir: null,
      registeredWineserverBin: null,
      hintWineBins: []
    })
  })

  test.each([
    [{ status: 'stopped' }, { status: 'stopped' }],
    [{ status: 'absent' }, { status: 'absent' }],
    [
      { status: 'refused', error: 'Invalid appId: "abc"' },
      { status: 'refused', error: 'Invalid appId: "abc"' }
    ]
  ])('maps the reply %j to %j', async (reply, expected) => {
    const { deps } = adapterDeps({ answer: () => reply })
    expect(await stopPerGameBridgeBottle(deps, APP)).toEqual(expected)
  })

  test.each([
    ['undefined', undefined],
    ['null', null],
    ['a string', 'stopped'],
    ['an array', [{ status: 'stopped' }]],
    ['an unknown status', { status: 'killed' }],
    ['a refusal with no text', { status: 'refused' }],
    ['a refusal with an empty text', { status: 'refused', error: '' }]
  ])('an unreadable reply (%s) is the fixed refusal', async (_name, reply) => {
    const { deps } = adapterDeps({ answer: () => reply })
    expect(await stopPerGameBridgeBottle(deps, APP)).toEqual({
      status: 'refused',
      error: 'Bottle stop answered unexpectedly'
    })
  })

  test('a rejection is the same refusal and logs one warn line holding its category word only', async () => {
    const { deps } = adapterDeps({
      answer: () => {
        throw new Error('steambridge:not-ready')
      }
    })

    expect(await stopPerGameBridgeBottle(deps, APP)).toEqual({
      status: 'refused',
      error: 'Bottle stop answered unexpectedly'
    })

    const warns = (logWarning as jest.Mock).mock.calls
    expect(warns).toHaveLength(1)
    expect(String(warns[0]?.[0])).toContain('(steambridge:not-ready)')
  })

  test('a rejection that carries a path logs the word `unknown`, never the path', async () => {
    const { deps } = adapterDeps({
      answer: () => {
        throw new Error('failed at /Users/someone/Bottles/GameLibSteamBridge-1')
      }
    })

    await stopPerGameBridgeBottle(deps, APP)

    const line = String((logWarning as jest.Mock).mock.calls[0][0])
    expect(line).toContain('(unknown)')
    expect(line).not.toContain('/Users/')
  })
})

describe('the three kill adapters (steambridge_bottle_stop, modes kill, end and end-with)', () => {
  const BOTTLE = `GameLibSteamBridge-${APP}`

  const killed = () => ({ answer: () => ({ killed: true }) })

  test('killBridgeBottleWineServer sends mode kill with the deadline and the facts, and answers true for { killed: true }', async () => {
    const { deps, calls } = adapterDeps(killed())

    expect(await killBridgeBottleWineServer(deps, APP, 15000)).toBe(true)

    expect(calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_BOTTLE_STOP,
        args: [
          {
            appId: APP,
            mode: 'kill',
            timeoutMs: 15000,
            facts: bridgeBottleFacts(deps, APP)
          }
        ]
      }
    ])
  })

  test('endPerGameBridgeBottleSession sends mode end with the bottle, the bound and the engine hint', async () => {
    const { deps, calls } = adapterDeps(killed())

    expect(
      await endPerGameBridgeBottleSession(deps, APP, BOTTLE, 10000, {
        wineserverBin: '/e/bin/wineserver'
      })
    ).toBe(true)

    expect(calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_BOTTLE_STOP,
        args: [
          {
            appId: APP,
            mode: 'end',
            bottleName: BOTTLE,
            timeoutMs: 10000,
            engineHint: '/e/bin/wineserver',
            facts: bridgeBottleFacts(deps, APP)
          }
        ]
      }
    ])
  })

  test('endPerGameBridgeBottleSession without a hint sends no engineHint, and without a bottle name sends no bottleName', async () => {
    const { deps, calls } = adapterDeps({ answer: () => ({ killed: false }) })

    expect(
      await endPerGameBridgeBottleSession(deps, APP, undefined, 10000)
    ).toBe(false)

    const sent = calls[0]?.args[0] as Record<string, unknown>
    expect(sent.mode).toBe('end')
    expect('bottleName' in sent).toBe(false)
    expect('engineHint' in sent).toBe(false)
  })

  test('endPerGameBridgeBottleSessionWith sends mode end-with with the bottle and the runner bin dir', async () => {
    const { deps, calls } = adapterDeps(killed())

    expect(
      await endPerGameBridgeBottleSessionWith(
        deps,
        APP,
        BOTTLE,
        '/r/bin',
        10000
      )
    ).toBe(true)

    expect(calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_BOTTLE_STOP,
        args: [
          {
            appId: APP,
            mode: 'end-with',
            bottleName: BOTTLE,
            runnerBinDir: '/r/bin',
            timeoutMs: 10000,
            facts: bridgeBottleFacts(deps, APP)
          }
        ]
      }
    ])
  })

  test('endPerGameBridgeBottleSessionWith with no runner bin dir (CrossOver) omits the member', async () => {
    const { deps, calls } = adapterDeps(killed())

    await endPerGameBridgeBottleSessionWith(deps, APP, BOTTLE, undefined, 10000)

    const sent = calls[0]?.args[0] as Record<string, unknown>
    expect(sent.mode).toBe('end-with')
    expect('runnerBinDir' in sent).toBe(false)
  })

  const callKill: Array<
    readonly [string, (deps: BottleLifecycleDeps) => Promise<boolean>]
  > = [
    [
      'killBridgeBottleWineServer',
      (d) => killBridgeBottleWineServer(d, APP, 1)
    ],
    [
      'endPerGameBridgeBottleSession',
      (d) => endPerGameBridgeBottleSession(d, APP, BOTTLE, 1)
    ],
    [
      'endPerGameBridgeBottleSessionWith',
      (d) => endPerGameBridgeBottleSessionWith(d, APP, BOTTLE, undefined, 1)
    ]
  ]

  describe.each(callKill)('%s', (name, run) => {
    test.each([
      ['{ killed: false }', { killed: false }],
      ['undefined', undefined],
      ['null', null],
      ['a string', 'true'],
      ['a truthy non-boolean', { killed: 1 }],
      ['an array', [{ killed: true }]],
      ['a stop-shaped answer', { status: 'stopped' }]
    ])('an answer of %s is false', async (_label, reply) => {
      const { deps } = adapterDeps({ answer: () => reply })
      expect(await run(deps)).toBe(false)
    })

    test('a rejection answers false with one warn line holding its category word, never a path', async () => {
      const { deps } = adapterDeps({
        answer: () => {
          throw new Error('steambridge:shutting-down')
        }
      })

      expect(await run(deps)).toBe(false)

      const warns = (logWarning as jest.Mock).mock.calls
      expect(warns).toHaveLength(1)
      const line = String(warns[0]?.[0])
      expect(line).toContain(name)
      expect(line).toContain('(steambridge:shutting-down)')
    })

    test('a throw while building the facts answers false and sends nothing', async () => {
      const { deps, calls } = adapterDeps()
      deps.config.getSettings = () => {
        throw new Error('settings unreadable')
      }

      expect(await run(deps)).toBe(false)
      expect(calls).toEqual([])
    })
  })
})
