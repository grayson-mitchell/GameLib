/**
 * bridgeInstallDriver.ts (95.2-15): the TS driver over the Rust bridge install op.
 *
 * Over a scripted rustInvoke, the DRM prefetch included (`steambridge_drm_prefetch`, 97.1-12; no module mocks): one op
 * call per flight, then the DRM tail only when the op answers `drmPrefetch`, then the owed finish in a `finally`; the refusal,
 * abort and panic frames (exactly one `done`); the join over a live install; and the arguments the op is sent (the
 * bottle only inside `bottleSettings`, the removal facts always).
 */
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import type { InstallArgs } from 'common/types'
import type { NonCrossoverEngine } from 'common/types/engine'
import * as logger from 'backend/logger'
import { getBottleDir } from 'backend/enginewine/twin'
import { createTestAbortRegistry } from 'backend/testUtils/testAbortRegistry'
import { createSteamGameSessionState } from '../gameSessionState'
import {
  installBridgeGame,
  resolveInstallEngineSettings,
  runBridgeInstallFlight
} from '../bridgeInstallDriver'
import type { SteamGameHandle } from '../router/steamGameHandle'

const APP_ID = '100'
const BOTTLE = `GameLibSteamBridge-${APP_ID}`
const ARGS = { path: '/Steam', platformToInstall: 'Windows' } as InstallArgs
const ENGINE: NonCrossoverEngine = {
  wineBin: '/engine/bin/wine64',
  wineserverBin: '/engine/bin/wineserver',
  label: 'Wine-Staging',
  version: '10.0',
  dxvk: null
}
const DONE = { status: 'done' }
const STEAMSTUB = { drmWrapper: 'steamstub', cegMarkers: ['.bind'] }
const PREFETCH = 'steambridge_drm_prefetch'

interface Call {
  channel: string
  args: unknown[]
}

/** A reply value, an Error to reject with, or a function answering the call. */
type Answer = unknown

/** A rustInvoke scripted by channel; a channel with no script rejects, as an unreachable op would. */
function scriptedRust(script: Record<string, Answer>) {
  const calls: Call[] = []
  const requestRustInvoke = (
    channel: string,
    args: unknown[]
  ): Promise<unknown> => {
    const call = { channel, args }
    calls.push(call)
    if (!(channel in script)) {
      return Promise.reject(new Error(`unscripted:${channel}`))
    }
    const answer = script[channel]
    if (answer instanceof Error) return Promise.reject(answer)
    if (typeof answer === 'function') return answer(call)
    return Promise.resolve(answer)
  }
  return { calls, requestRustInvoke }
}

function frames(): {
  sent: unknown[]
  sendFrontendMessage: (channel: string, payload: unknown) => void
} {
  const sent: unknown[] = []
  return {
    sent,
    sendFrontendMessage: (channel, payload) => {
      if (channel === 'gameStatusUpdate') sent.push(payload)
    }
  }
}

interface FakeOptions {
  userHome?: string
  lease?: { ok: true } | { ok: false; reason: string }
  withRemovalReaders?: boolean
  drmRunnerBinDir?: string
  noSession?: boolean
}

function gameOver(
  script: Record<string, Answer>,
  options: FakeOptions = {}
): {
  game: SteamGameHandle
  rust: ReturnType<typeof scriptedRust>
  frames: ReturnType<typeof frames>
  events: string[]
  prefetches: unknown[]
  release: jest.Mock
} {
  const rust = scriptedRust(script)
  const status = frames()
  const events: string[] = []
  const prefetches: unknown[] = []
  const release = jest.fn()
  const lease = options.lease ?? { ok: true }
  const deps = {
    requestRustInvoke: (channel: string, args: unknown[]) => {
      events.push(channel)
      if (channel === PREFETCH) prefetches.push(args[0])
      return rust.requestRustInvoke(channel, args)
    },
    sendFrontendMessage: status.sendFrontendMessage,
    appRuntime: { events: { emit: jest.fn() } },
    aborts: createTestAbortRegistry(),
    steamSession: options.noSession
      ? undefined
      : { gameSession: createSteamGameSessionState() },
    steamUser: {
      acquireAuthenticated: jest.fn(() =>
        Promise.resolve('reason' in lease ? lease : { ...lease, release })
      )
    },
    paths: { userHome: options.userHome ?? '/home/nobody' },
    config: { getSettings: () => ({ wineVersion: undefined }) },
    steamLaunchRuntime: {
      drmRunners: {
        getDrmBridgeRunner: () => options.drmRunnerBinDir !== undefined,
        drmRunnerBinDir: () => options.drmRunnerBinDir
      }
    },
    libraryManagers: {},
    ...(options.withRemovalReaders === false
      ? {}
      : {
          steamBottle: {
            configStore: () => ({ get_nodefault: () => 'GameLibSteam' })
          }
        })
  }
  return {
    game: { appId: APP_ID, deps } as unknown as SteamGameHandle,
    rust,
    frames: status,
    events,
    prefetches,
    release
  }
}

const of = (calls: Call[], channel: string) =>
  calls.filter((c) => c.channel === channel)
const dones = (sent: unknown[]) =>
  sent.filter((p) => (p as { status?: string }).status === 'done')

const ok = (drmPrefetch: unknown = null) => ({
  steambridge_install: { result: DONE, drmPrefetch },
  steambridge_install_finish: { sent: true }
})

describe('bridgeInstallDriver.runBridgeInstallFlight', () => {
  let warn: jest.SpyInstance
  beforeEach(() => {
    warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => undefined)
  })
  afterEach(() => {
    warn.mockRestore()
  })

  it('a success with no drmPrefetch calls the op once and then the finish, with no tail', async () => {
    const { game, rust, events, prefetches, frames: f } = gameOver(ok())

    const result = await runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)

    expect(result).toEqual(DONE)
    expect(events).toEqual([
      'steambridge_install',
      'steambridge_install_finish'
    ])
    expect(prefetches).toEqual([])
    expect(of(rust.calls, 'steambridge_install_finish')[0]?.args).toEqual([
      { appId: APP_ID }
    ])
    // Rust sends the one `done` and the one toast through the finish: the driver sends nothing.
    expect(f.sent).toEqual([])
  })

  it('a SteamStub drmPrefetch runs the prefetch op once between the install op and the finish', async () => {
    const { game, events, prefetches } = gameOver({
      ...ok(STEAMSTUB),
      [PREFETCH]: { status: 'ok' }
    })

    const result = await runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)

    expect(result).toEqual(DONE)
    expect(events).toEqual([
      'steambridge_install',
      PREFETCH,
      'steambridge_install_finish'
    ])
    expect(prefetches).toEqual([
      { appId: APP_ID, drmWrapper: 'steamstub', cegMarkers: ['.bind'] }
    ])
    expect(warn).not.toHaveBeenCalled()
  })

  it('a prefetch that answers error is one warning, and the install still finishes and answers its result', async () => {
    const { game, events } = gameOver({
      ...ok(STEAMSTUB),
      [PREFETCH]: { status: 'error', step: 'component', cause: 'cdn down' }
    })

    const result = await runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)

    expect(result).toEqual(DONE)
    expect(events).toEqual([
      'steambridge_install',
      PREFETCH,
      'steambridge_install_finish'
    ])
    expect(warn).toHaveBeenCalledTimes(1)
    expect(JSON.stringify(warn.mock.calls[0])).toContain('component')
  })

  it('a prefetch that is rejected still finishes and answers the install result', async () => {
    const { game, events } = gameOver({
      ...ok(STEAMSTUB),
      [PREFETCH]: new Error('steambridge:not-ready')
    })

    const result = await runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)

    expect(result).toEqual(DONE)
    expect(events).toEqual([
      'steambridge_install',
      PREFETCH,
      'steambridge_install_finish'
    ])
    expect(warn).toHaveBeenCalled()
  })

  it('an unreadable prefetch answer never fails the install', async () => {
    const { game } = gameOver({ ...ok(STEAMSTUB), [PREFETCH]: 'banana' })

    await expect(
      runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)
    ).resolves.toEqual(DONE)
  })

  it('a finish that rejects does not fail the install', async () => {
    const { game } = gameOver({
      steambridge_install: { result: DONE, drmPrefetch: null },
      steambridge_install_finish: new Error('steambridge:shutting-down')
    })

    await expect(
      runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)
    ).resolves.toEqual(DONE)
  })

  it('a drmPrefetch beside an error result is refused by the narrower, so no tail runs', async () => {
    const { game, events } = gameOver({
      steambridge_install: {
        result: { status: 'error', error: 'x' },
        drmPrefetch: STEAMSTUB
      },
      steambridge_install_finish: { sent: false }
    })

    const result = await runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)

    expect(result.status).toBe('error')
    expect(events).toEqual([
      'steambridge_install',
      'steambridge_install_finish'
    ])
  })

  it('an error or an abort from the op passes through with no TS done (Rust sent its own)', async () => {
    for (const status of ['error', 'abort']) {
      const { game, frames: f } = gameOver({
        steambridge_install: {
          result: status === 'abort' ? { status } : { status, error: 'no' },
          drmPrefetch: null
        },
        steambridge_install_finish: { sent: false }
      })
      const result = await runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)
      expect(result.status).toBe(status)
      expect(dones(f.sent)).toEqual([])
    }
  })

  it('a signal already aborted sends one done, answers abort and calls neither channel', async () => {
    const { game, rust, frames: f } = gameOver(ok())
    const controller = new AbortController()
    controller.abort()

    const result = await runBridgeInstallFlight(
      game,
      ARGS,
      BOTTLE,
      ENGINE,
      controller.signal
    )

    expect(result).toEqual({ status: 'abort' })
    expect(rust.calls).toEqual([])
    expect(dones(f.sent)).toHaveLength(1)
  })

  it('a cancel that lands while the settings are read sends one done and calls neither channel', async () => {
    const { game, rust, frames: f } = gameOver(ok())
    const controller = new AbortController()

    const flight = runBridgeInstallFlight(
      game,
      ARGS,
      BOTTLE,
      ENGINE,
      controller.signal
    )
    controller.abort()

    await expect(flight).resolves.toEqual({ status: 'abort' })
    expect(rust.calls).toEqual([])
    expect(dones(f.sent)).toHaveLength(1)
  })

  it.each([
    ['steambridge:not-ready', 'error'],
    ['steambridge_install:bad-args', 'error'],
    ['steambridge_install:not-macos', 'error'],
    ['a transport failure at /Users/someone/secret', 'error'],
    ['steambridge:shutting-down', 'abort']
  ])(
    'an op refused before it ran (%s) sends one done and answers %s',
    async (word, status) => {
      const { game, frames: f } = gameOver({
        steambridge_install: new Error(word),
        steambridge_install_finish: { sent: false }
      })

      const result = await runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)

      expect(result.status).toBe(status)
      expect(dones(f.sent)).toHaveLength(1)
    }
  )

  it('a panic answers an error with no TS done (the Rust guard sent it)', async () => {
    const {
      game,
      events,
      frames: f
    } = gameOver({
      steambridge_install: new Error('steambridge_install:panic'),
      steambridge_install_finish: { sent: false }
    })

    const result = await runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)

    expect(result.status).toBe('error')
    expect(dones(f.sent)).toEqual([])
    expect(events).toEqual([
      'steambridge_install',
      'steambridge_install_finish'
    ])
  })

  it('two concurrent calls make one op call and share its result', async () => {
    let release: (reply: unknown) => void = () => undefined
    const held = new Promise<unknown>((resolve) => {
      release = resolve
    })
    const { game, rust } = gameOver({
      steambridge_install: () => held,
      steambridge_install_finish: { sent: true }
    })

    const first = runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)
    const second = runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)
    await new Promise((resolve) => setImmediate(resolve))
    expect(of(rust.calls, 'steambridge_install')).toHaveLength(1)
    release({ result: DONE, drmPrefetch: null })

    const [a, b] = await Promise.all([first, second])
    expect(a).toEqual(DONE)
    expect(b).toEqual(DONE)
    expect(of(rust.calls, 'steambridge_install')).toHaveLength(1)
    expect(of(rust.calls, 'steambridge_install_finish')).toHaveLength(1)
  })
})

describe('bridgeInstallDriver op arguments', () => {
  it('sends the settings with the bottle inside them only, the removal facts and the install args', async () => {
    const { game, rust } = gameOver(ok(), { drmRunnerBinDir: '/runner/bin' })

    await runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)

    const [sent] = of(rust.calls, 'steambridge_install')[0]?.args as [
      Record<string, unknown>
    ]
    expect(Object.keys(sent).sort()).toEqual([
      'appId',
      'bottleSettings',
      'installArgs',
      'removal'
    ])
    expect(sent.installArgs).toEqual({ ...ARGS })
    // A runner the TS registry still holds is never sent: Rust reads its own registry (97.3-11).
    expect(sent.removal).toEqual({
      knownInstalls: [],
      selfKey: 'steam:100',
      protectedRoots: [
        '/home/nobody',
        '/home/nobody/Desktop',
        '/home/nobody/Documents',
        '/home/nobody/Downloads',
        '/home/nobody/Applications'
      ],
      protectedNames: ['GameLibSteam']
    })
    const { bottleSettings, ...rest } = sent
    expect(
      (bottleSettings as { wineCrossoverBottle: string }).wineCrossoverBottle
    ).toBe(BOTTLE)
    expect(JSON.stringify(rest)).not.toContain('GameLibSteamBridge')
  })

  it('sends redistSkipped, never settings, when there is no usable engine', async () => {
    // The bottle exists (installEngine null) and the engine decision cannot be read: the pass is skipped.
    const { game, rust } = gameOver(ok())

    await runBridgeInstallFlight(game, ARGS, BOTTLE, null)

    const [sent] = of(rust.calls, 'steambridge_install')[0]?.args as [
      Record<string, unknown>
    ]
    expect(typeof sent.redistSkipped).toBe('string')
    expect(sent).not.toHaveProperty('bottleSettings')
    expect(sent).not.toHaveProperty('wineserverBinDir')
    expect(sent).toHaveProperty('removal')
  })

  it('sends unreadable known installs (null, never an empty list) when the removal facts cannot be built', async () => {
    const { game, rust } = gameOver(ok(), { withRemovalReaders: false })

    await runBridgeInstallFlight(game, ARGS, BOTTLE, ENGINE)

    const [sent] = of(rust.calls, 'steambridge_install')[0]?.args as [
      { removal: Record<string, unknown> }
    ]
    expect(sent.removal).toEqual({
      knownInstalls: null,
      selfKey: 'steam:100',
      protectedRoots: [],
      protectedNames: []
    })
  })
})

describe('bridgeInstallDriver.installBridgeGame', () => {
  let home: string
  beforeEach(() => {
    home = mkdtempSync(join(tmpdir(), 'bridge-driver-'))
    // The per-game bottle already exists, so no provisioning runs.
    const dir = getBottleDir({ userHome: home }, BOTTLE)
    mkdirSync(dir, { recursive: true })
    writeFileSync(join(dir, 'cxbottle.conf'), '')
  })
  afterEach(() => rmSync(home, { recursive: true, force: true }))

  it('a refused lease answers the refusal result and calls nothing', async () => {
    const { game, rust } = gameOver(ok(), {
      userHome: home,
      lease: { ok: false, reason: 'shutting-down' }
    })

    await expect(installBridgeGame(game, ARGS)).resolves.toEqual({
      status: 'abort'
    })
    expect(rust.calls).toEqual([])
  })

  it('runs the op under the lease and releases it', async () => {
    const { game, events, release } = gameOver(ok(), { userHome: home })

    await expect(installBridgeGame(game, ARGS)).resolves.toEqual(DONE)
    expect(events.filter((c) => c.startsWith('steambridge_'))).toEqual([
      'steambridge_install',
      'steambridge_install_finish'
    ])
    expect(release).toHaveBeenCalledTimes(1)
  })

  it('a throw before the op ran sends one done, rethrows and still releases the lease', async () => {
    const {
      game,
      frames: f,
      release
    } = gameOver(ok(), {
      userHome: home,
      noSession: true
    })

    await expect(installBridgeGame(game, ARGS)).rejects.toThrow()
    expect(dones(f.sent)).toHaveLength(1)
    expect(release).toHaveBeenCalledTimes(1)
  })
})

describe('resolveInstallEngineSettings reads the composed bottle settings from Rust (97.3-12)', () => {
  const SETTINGS_CHANNEL = 'steambridge_bridge_bottle_settings'
  const SETTINGS = {
    wineVersion: { bin: '/r/wine', name: 'Runner', type: 'crossover' },
    wineCrossoverBottle: BOTTLE
  }

  it('answers the settings of the op for a CrossOver install, asking for the app only', async () => {
    const { game, rust } = gameOver({
      [SETTINGS_CHANNEL]: { live: true, settings: SETTINGS }
    })
    await expect(
      resolveInstallEngineSettings(game, BOTTLE, 'crossover')
    ).resolves.toEqual({ settings: SETTINGS })
    expect(rust.calls).toEqual([
      { channel: SETTINGS_CHANNEL, args: [{ appId: APP_ID }] }
    ])
  })

  it('skips the wine steps with a fixed reason when Rust cannot answer, and never throws', async () => {
    const { game } = gameOver({
      [SETTINGS_CHANNEL]: new Error('steambridge:not-ready')
    })
    const warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => {})
    await expect(
      resolveInstallEngineSettings(game, BOTTLE, 'crossover')
    ).resolves.toEqual({ skipped: 'bridge bottle settings unavailable' })
    warn.mockRestore()
  })

  it('asks nothing of the op for a non-CrossOver engine', async () => {
    const { game, rust } = gameOver({})
    const result = await resolveInstallEngineSettings(game, BOTTLE, ENGINE)
    expect('settings' in result).toBe(true)
    expect(rust.calls).toEqual([])
  })
})
