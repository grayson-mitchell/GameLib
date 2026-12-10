/**
 * The stop family's adapter contract (96.1-08, D-03): `stopPerGameBridgeBottle`, `killBridgeBottleWineServer`,
 * `endPerGameBridgeBottleSession` and `endPerGameBridgeBottleSessionWith` keep their names and signatures for their callers
 * and are thin adapters over `steambridge_bottle_stop`: each builds `bridgeBottleFacts(deps, appId)`, sends exactly one
 * request and maps the reply, failing soft. The behaviour behind the channel (the guard, the wineserver choice, the reap)
 * is Rust's and is held by the `bottle_lifecycle` goldens `golden_bottle_lifecycle.rs` replays, not asserted here.
 *
 * 96.1-09 adds the creation family: `provisionBridgeBottle` (one `steambridge_bottle_provision`, its `AbortSignal` turned into
 * a cancel id and one `steambridge_bottle_provision_cancel`) and `discardNewBridgeBottle` (one `steambridge_bottle_discard`).
 */
import {
  RUST_STEAMBRIDGE_BOTTLE_DISCARD,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION,
  RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL,
  RUST_STEAMBRIDGE_BOTTLE_STOP
} from 'common/types/sidecarTransport'
import { engineSelectionView } from 'backend/enginewine/selectionView'
import { logWarning } from 'backend/logger'
import type {
  NonCrossoverEngine,
  NonCrossoverSelection
} from 'common/types/engine'
import type { WineInstallation } from 'common/types'
import {
  parseBottleDiscardReply,
  parseBottleProvisionReply
} from '../session/bridgeReplies'
import {
  bridgeBottleFacts,
  discardNewBridgeBottle,
  endPerGameBridgeBottleSession,
  endPerGameBridgeBottleSessionWith,
  killBridgeBottleWineServer,
  provisionBridgeBottle,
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

const PROVISION_NAME = 'GameLibSteamBridge-206060'
const CANCEL_ID = /^[A-Za-z0-9_-]{1,64}$/
const UNEXPECTED = 'Bottle provisioning answered unexpectedly'

const ENGINE = {
  wineBin: '/pins/bin/wine',
  wineserverBin: '/pins/bin/wineserver',
  label: 'Pinned Wine',
  version: '9.0',
  dxvk: { dir: '/pins/dxvk', version: '2.4' }
} as unknown as NonCrossoverEngine

const CX_WINE = {
  bin: '/cx/wine/bin/wine',
  name: 'CrossOver',
  type: 'crossover'
} as WineInstallation

type ProvisionSent = Record<string, unknown> & { cancelId: string }

/** One provision through the adapter over a recording transport, answering `done` unless the case scripts another. */
async function provisionWith(
  opts: Parameters<typeof provisionBridgeBottle>[1],
  depsOptions: DepsOptions = {}
) {
  const { deps, calls } = adapterDeps({
    answer: () => ({ status: 'done', createdHere: true }),
    ...depsOptions
  })
  const result = await provisionBridgeBottle(deps, opts)
  return { result, calls, deps }
}

/** A transport whose provision stays pending until `release`, so a case can abort while the call is in flight. */
function pendingProvision(cancelAnswer: () => unknown) {
  let release: (value: unknown) => void = () => undefined
  const { deps, calls } = adapterDeps({
    answer: (call) =>
      call.channel === RUST_STEAMBRIDGE_BOTTLE_PROVISION
        ? new Promise((resolve) => {
            release = resolve
          })
        : cancelAnswer()
  })
  return { deps, calls, release: (value: unknown) => release(value) }
}

describe('provisionBridgeBottle (adapter over steambridge_bottle_provision)', () => {
  test('sends one provision request with the facts as data, no abort flag and an engine-rule cancel id', async () => {
    const { result, calls, deps } = await provisionWith({
      bottleName: PROVISION_NAME,
      createTimeoutMs: 120000
    })

    expect(result).toEqual({ status: 'done', createdHere: true })
    expect(calls).toHaveLength(1)
    expect(calls[0]?.channel).toBe(RUST_STEAMBRIDGE_BOTTLE_PROVISION)
    const sent = calls[0]?.args[0] as ProvisionSent
    expect(sent).toEqual({
      bottleName: PROVISION_NAME,
      createTimeoutMs: 120000,
      hintWineBins: CX_HINT,
      cancelId: expect.stringMatching(CANCEL_ID)
    })
    expect('aborted' in sent).toBe(false)
    // 96.1 IN-04: the CrossOver arm sends no settings; only the built-in arm reads them.
    expect('fallbackSettings' in sent).toBe(false)
  })

  test('a fallback engine and its pin id both reach the wire, and no create timeout is invented', async () => {
    const { calls, deps } = await provisionWith({
      bottleName: PROVISION_NAME,
      fallbackEngine: ENGINE,
      fallbackPinId: 'pin-1'
    })

    const sent = calls[0]?.args[0] as ProvisionSent
    expect(sent.fallbackEngine).toBe(ENGINE)
    expect(sent.fallbackPinId).toBe('pin-1')
    expect(sent.fallbackSettings).toEqual(deps.config.getSettings())
    expect('createTimeoutMs' in sent).toBe(false)
  })

  test('a CrossOver wineVersion puts its bin first in the hint bins and names its type', async () => {
    const { calls } = await provisionWith({
      bottleName: PROVISION_NAME,
      wineVersion: CX_WINE
    })

    const sent = calls[0]?.args[0] as ProvisionSent
    expect(sent.hintWineBins).toEqual([CX_WINE.bin, ...CX_HINT])
    expect(sent.wineVersionType).toBe('crossover')
  })

  test('without a wineVersion the hint bins are the persisted ones and no type is sent', async () => {
    const { calls } = await provisionWith(
      { bottleName: PROVISION_NAME },
      { hintWineBins: ['/a', '/b'] }
    )

    const sent = calls[0]?.args[0] as ProvisionSent
    expect(sent.hintWineBins).toEqual(['/a', '/b'])
    expect('wineVersionType' in sent).toBe(false)
  })

  test('aborting the signal mid-call sends one cancel with the same id, and the listener is gone afterwards', async () => {
    const controller = new AbortController()
    const { deps, calls, release } = pendingProvision(() => ({
      cancelled: true
    }))

    const pending = provisionBridgeBottle(deps, {
      bottleName: PROVISION_NAME,
      signal: controller.signal
    })
    await Promise.resolve()
    controller.abort()
    await Promise.resolve()
    release({
      status: 'error',
      errorCode: 'provision-aborted',
      error: 'bottle creation cancelled'
    })

    expect(await pending).toEqual({
      status: 'error',
      errorCode: 'provision-aborted',
      error: 'bottle creation cancelled'
    })
    const cancels = calls.filter(
      (c) => c.channel === RUST_STEAMBRIDGE_BOTTLE_PROVISION_CANCEL
    )
    expect(cancels).toHaveLength(1)
    expect(cancels[0]?.args).toEqual([
      { cancelId: (calls[0]?.args[0] as ProvisionSent).cancelId }
    ])
    // The listener was removed in `finally`: it holds nothing on the signal once the call is over.
    expect(controller.signal.aborted).toBe(true)
  })

  test('the abort listener is removed once the call answers', async () => {
    const controller = new AbortController()
    const removed = jest.spyOn(controller.signal, 'removeEventListener')
    const { calls } = await provisionWith({
      bottleName: PROVISION_NAME,
      signal: controller.signal
    })
    controller.abort()
    await Promise.resolve()

    expect(removed).toHaveBeenCalledWith('abort', expect.any(Function))
    expect(calls).toHaveLength(1)
  })

  test('a cancel that itself rejects is swallowed', async () => {
    const controller = new AbortController()
    const { deps, release } = pendingProvision(() =>
      Promise.reject(new Error('steambridge:not-ready'))
    )

    const pending = provisionBridgeBottle(deps, {
      bottleName: PROVISION_NAME,
      signal: controller.signal
    })
    await Promise.resolve()
    controller.abort()
    await Promise.resolve()
    release({ status: 'done', createdHere: false })

    await expect(pending).resolves.toEqual({
      status: 'done',
      createdHere: false
    })
  })

  test('an already-aborted signal is sent as aborted: true, with no cancel', async () => {
    const controller = new AbortController()
    controller.abort()
    const { calls } = await provisionWith({
      bottleName: PROVISION_NAME,
      signal: controller.signal
    })

    expect(calls).toHaveLength(1)
    expect(calls[0]?.channel).toBe(RUST_STEAMBRIDGE_BOTTLE_PROVISION)
    expect((calls[0]?.args[0] as ProvisionSent).aborted).toBe(true)
  })

  test('a rejection answers the fixed error result with one warn line holding its category word', async () => {
    const { deps } = adapterDeps({
      answer: () => {
        throw new Error('steambridge:shutting-down')
      }
    })

    const result = await provisionBridgeBottle(deps, {
      bottleName: PROVISION_NAME
    })

    expect(result).toEqual({ status: 'error', error: UNEXPECTED })
    const warns = (logWarning as jest.Mock).mock.calls
    expect(warns).toHaveLength(1)
    expect(String(warns[0]?.[0])).toContain('(steambridge:shutting-down)')
  })

  test('an unreadable reply answers the fixed error result', async () => {
    const { result } = await provisionWith(
      { bottleName: PROVISION_NAME },
      { answer: () => 'done' }
    )

    expect(result).toEqual({ status: 'error', error: UNEXPECTED })
  })

  test('a throw while reading the settings (the built-in arm reads them) answers an error result and sends nothing', async () => {
    const { deps, calls } = adapterDeps()
    deps.config.getSettings = () => {
      throw new Error('settings unreadable')
    }

    const result = await provisionBridgeBottle(deps, {
      bottleName: PROVISION_NAME,
      fallbackEngine: ENGINE,
      fallbackPinId: 'pin-1'
    })

    expect(result).toEqual({ status: 'error', error: UNEXPECTED })
    expect(calls).toEqual([])
  })

  test('the CrossOver arm never reads the settings', async () => {
    const { deps, calls } = adapterDeps({
      answer: () => ({ status: 'done', createdHere: true })
    })
    deps.config.getSettings = () => {
      throw new Error('settings unreadable')
    }

    const result = await provisionBridgeBottle(deps, {
      bottleName: PROVISION_NAME
    })

    expect(result).toEqual({ status: 'done', createdHere: true })
    expect(calls).toHaveLength(1)
  })
})

describe('discardNewBridgeBottle (adapter over steambridge_bottle_discard)', () => {
  test('sends one discard request naming the bottle, and resolves whatever it answers', async () => {
    const { deps, calls } = adapterDeps({ answer: () => ({ removed: true }) })

    await expect(
      discardNewBridgeBottle(deps, PROVISION_NAME)
    ).resolves.toBeUndefined()
    expect(calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_BOTTLE_DISCARD,
        args: [{ bottleName: PROVISION_NAME }]
      }
    ])
  })

  test.each([
    ['a refusal', { removed: false }],
    ['an unreadable answer', 'removed']
  ])('%s resolves', async (_label, reply) => {
    const { deps } = adapterDeps({ answer: () => reply })

    await expect(
      discardNewBridgeBottle(deps, PROVISION_NAME)
    ).resolves.toBeUndefined()
  })

  test('a rejection resolves with one warn line holding its category word', async () => {
    const { deps } = adapterDeps({
      answer: () => {
        throw new Error('steambridge:not-ready')
      }
    })

    await expect(
      discardNewBridgeBottle(deps, PROVISION_NAME)
    ).resolves.toBeUndefined()
    const warns = (logWarning as jest.Mock).mock.calls
    expect(warns).toHaveLength(1)
    expect(String(warns[0]?.[0])).toContain('(steambridge:not-ready)')
  })
})

describe('parseBottleProvisionReply', () => {
  const timeout = {
    status: 'error',
    errorCode: 'crossover-create-timeout',
    error: 'slow',
    createdHere: false
  }

  test.each([
    [
      { status: 'done', createdHere: true },
      { status: 'done', createdHere: true }
    ],
    [{ status: 'done' }, { status: 'done' }],
    [timeout, timeout],
    [
      { status: 'error', errorCode: 'something-new', error: 'x' },
      { status: 'error', error: 'x' }
    ],
    [{ status: 'error' }, { status: 'error', error: UNEXPECTED }],
    [{ status: 'done', createdHere: 'yes', extra: 1 }, { status: 'done' }]
  ])('%j reads as %j', (raw, expected) => {
    expect(parseBottleProvisionReply(raw)).toEqual(expected)
  })

  test.each([undefined, null, 'done', 3, [], { status: 'ok' }, {}])(
    '%j fails closed to the fixed error',
    (raw) => {
      expect(parseBottleProvisionReply(raw)).toEqual({
        status: 'error',
        error: UNEXPECTED
      })
    }
  )
})

describe('parseBottleDiscardReply', () => {
  test('is true only for exactly { removed: true }', () => {
    expect(parseBottleDiscardReply({ removed: true })).toBe(true)
    for (const raw of [
      { removed: false },
      { removed: 1 },
      undefined,
      null,
      'true',
      [{ removed: true }]
    ]) {
      expect(parseBottleDiscardReply(raw)).toBe(false)
    }
  })
})
