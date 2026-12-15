import { relogDrmTrace } from '../../gameDrmLaunch'
import { createSteamGameSessionState } from '../../gameSessionState'
import type { SteamGameHandle } from '../../router/steamGameHandle'
import {
  bindBridgeSessionGeneration,
  expectBridgeSessionReactions,
  registerBridgeSessionEvents
} from '../bridgeSessionReactions'
import * as logger from 'backend/logger'
import { notify } from 'backend/dialog/dialog'
import { publishOverlayExitNotice } from 'backend/enginewine/state'
import { maybeNotifyDrmModeFailed } from '../bridgeLaunchNotices'
import {
  pushDirectLaunchNotice,
  reportDirectLaunchEarlyExit
} from '../bridgeDirectLaunchOutcome'
import { watchOverlayAttach } from '../overlay/overlayAttachWatch'

jest.mock('../../gameDrmLaunch', () => ({
  ...jest.requireActual('../../gameDrmLaunch'),
  relogDrmTrace: jest.fn()
}))
jest.mock('backend/dialog/dialog', () => ({
  ...jest.requireActual('backend/dialog/dialog'),
  notify: jest.fn()
}))
jest.mock('backend/enginewine/state', () => ({
  ...jest.requireActual('backend/enginewine/state'),
  publishOverlayExitNotice: jest.fn()
}))
jest.mock('../bridgeLaunchNotices', () => ({
  ...jest.requireActual('../bridgeLaunchNotices'),
  maybeNotifyDrmModeFailed: jest.fn()
}))
jest.mock('../bridgeDirectLaunchOutcome', () => ({
  ...jest.requireActual('../bridgeDirectLaunchOutcome'),
  pushDirectLaunchNotice: jest.fn(),
  reportDirectLaunchEarlyExit: jest.fn()
}))
jest.mock('../overlay/overlayAttachWatch', () => ({
  ...jest.requireActual('../overlay/overlayAttachWatch'),
  watchOverlayAttach: jest.fn()
}))

type Listener = (event: unknown, ...args: unknown[]) => void

const APP_ID = '206060'

function setup() {
  const session = createSteamGameSessionState()
  const steamGame = {
    appId: APP_ID,
    deps: {
      steamSession: { gameSession: session },
      paths: { userHome: '/home/player' },
      aborts: {},
      sendFrontendMessage: jest.fn()
    }
  } as unknown as SteamGameHandle
  let listener: Listener | undefined
  let channel: string | undefined
  registerBridgeSessionEvents(
    {
      on: (name: string, fn: Listener) => {
        channel = name
        listener = fn
      }
    },
    () => session
  )
  const send = (frame: unknown) => {
    if (!listener) throw new Error('no listener registered')
    listener({}, frame)
  }
  return { session, steamGame, send, channelOf: () => channel }
}

const frame = (
  extra: Record<string, unknown>,
  generation = 3,
  atMs = 1000
) => ({
  appId: APP_ID,
  generation,
  atMs,
  ...extra
})

const stopped = (generation = 3) =>
  frame(
    { event: 'stopped', reason: 'game-gone', endedOnItsOwn: true },
    generation,
    5000
  )

describe('bridge session reactions: the frame and the DRM relog', () => {
  beforeEach(() => {
    jest.mocked(relogDrmTrace).mockClear()
  })

  it('listens on the steamBridgeSessionEvent channel', () => {
    expect(setup().channelOf()).toBe('steamBridgeSessionEvent')
  })

  it('re-logs a DRM launch trace once, when the game is gone', () => {
    const { steamGame, send } = setup()
    expectBridgeSessionReactions(steamGame, { drm: { traceFile: '/t/trace' } })
    bindBridgeSessionGeneration(steamGame, 3)
    send(stopped())
    expect(relogDrmTrace).toHaveBeenCalledTimes(1)
    expect(relogDrmTrace).toHaveBeenCalledWith(APP_ID, '/t/trace')
    send(stopped())
    expect(relogDrmTrace).toHaveBeenCalledTimes(1)
  })

  it('ignores an older generation and another app once the op has answered', () => {
    const { steamGame, send } = setup()
    expectBridgeSessionReactions(steamGame, { drm: { traceFile: '/t/trace' } })
    bindBridgeSessionGeneration(steamGame, 3)
    send(stopped(2))
    send({ ...stopped(3), appId: '730' })
    expect(relogDrmTrace).not.toHaveBeenCalled()
  })

  it('does nothing for an app with no registered reactions', () => {
    const { send } = setup()
    send(stopped())
    expect(relogDrmTrace).not.toHaveBeenCalled()
  })

  it('does nothing for a launch whose arms hold no reaction', () => {
    const { steamGame, send } = setup()
    expectBridgeSessionReactions(steamGame, {})
    bindBridgeSessionGeneration(steamGame, 3)
    send(stopped())
    expect(relogDrmTrace).not.toHaveBeenCalled()
  })

  it('logs one warn word for a malformed frame and does nothing', () => {
    const warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => {})
    const { steamGame, send } = setup()
    expectBridgeSessionReactions(steamGame, { drm: { traceFile: '/t/trace' } })
    bindBridgeSessionGeneration(steamGame, 3)
    send({ ...stopped(), extra: 1 })
    send({ appId: APP_ID })
    expect(relogDrmTrace).not.toHaveBeenCalled()
    expect(warn).toHaveBeenCalledTimes(2)
    expect(String(warn.mock.calls[0]?.[0])).toContain('malformed')
    warn.mockRestore()
  })

  it('a later launch of the same app replaces the reactions and ignores the older launch', () => {
    const { steamGame, send, session } = setup()
    expectBridgeSessionReactions(steamGame, { drm: { traceFile: '/t/first' } })
    bindBridgeSessionGeneration(steamGame, 3)
    expectBridgeSessionReactions(steamGame, { drm: { traceFile: '/t/second' } })
    // The first launch's stop arrives before the second launch's op has answered: it is not the second launch's.
    send(stopped(3))
    expect(relogDrmTrace).not.toHaveBeenCalled()
    bindBridgeSessionGeneration(steamGame, 4)
    send(stopped(4))
    expect(relogDrmTrace).toHaveBeenCalledTimes(1)
    expect(relogDrmTrace).toHaveBeenCalledWith(APP_ID, '/t/second')
    expect(session.bridgeSessionReactions.size).toBe(1)
  })
})

const spawned = (monitored: boolean, atMs = 100) =>
  frame({ event: 'spawned', monitored }, 3, atMs)
const firstMatch = (atMs: number) => frame({ event: 'first-match' }, 3, atMs)
const settled = (atMs: number, wrapperCode?: number) =>
  frame(
    {
      event: 'launcher-settled',
      ...(wrapperCode === undefined ? {} : { wrapperCode })
    },
    3,
    atMs
  )
const stoppedAt = (atMs: number, endedOnItsOwn = true) =>
  frame({ event: 'stopped', reason: 'game-gone', endedOnItsOwn }, 3, atMs)
const failed = (failure = 'wine-launch-failed') =>
  frame({ event: 'launch-failed', failure }, 3, 50)

/** Lets the notices' awaited pushes settle. */
const flush = () => jest.advanceTimersByTimeAsync(0)

const armed = (arms: Parameters<typeof expectBridgeSessionReactions>[1]) => {
  const ctx = setup()
  expectBridgeSessionReactions(ctx.steamGame, arms)
  bindBridgeSessionGeneration(ctx.steamGame, 3)
  return ctx
}

describe('bridge session reactions: the overlay arm', () => {
  beforeEach(() => {
    jest.useFakeTimers()
    jest.mocked(notify).mockClear()
    jest.mocked(publishOverlayExitNotice).mockReset().mockResolvedValue(true)
    jest.mocked(watchOverlayAttach).mockReset().mockResolvedValue({
      attached: false
    })
  })
  afterEach(() => {
    jest.useRealTimers()
  })

  it('starts the attach watch once, at the first match', () => {
    const { send } = armed({ overlay: true, launchStartedAt: 1234 })
    send(spawned(true))
    expect(watchOverlayAttach).not.toHaveBeenCalled()
    send(firstMatch(2000))
    send(firstMatch(2100))
    expect(watchOverlayAttach).toHaveBeenCalledTimes(1)
    const [opts] = jest.mocked(watchOverlayAttach).mock.calls[0] ?? []
    expect(opts).toMatchObject({ appId: APP_ID, launchStartedAt: 1234 })
    expect(opts).not.toHaveProperty('timeoutMs')
  })

  it('gives a DRM launch the DRM attach timeout', () => {
    const { send } = armed({
      overlay: true,
      drm: { traceFile: '/t/trace' }
    })
    send(firstMatch(2000))
    const [opts] = jest.mocked(watchOverlayAttach).mock.calls[0] ?? []
    expect(opts).toHaveProperty('timeoutMs', 30_000)
  })

  it('starts the watch at spawn when no monitor started, and once only', () => {
    const { send } = armed({ overlay: true })
    send(spawned(false))
    expect(watchOverlayAttach).toHaveBeenCalledTimes(1)
    send(firstMatch(2000))
    expect(watchOverlayAttach).toHaveBeenCalledTimes(1)
  })

  it('starts no watch for a launch without the overlay', () => {
    const { send } = armed({})
    send(spawned(false))
    send(firstMatch(2000))
    expect(watchOverlayAttach).not.toHaveBeenCalled()
  })

  it('publishes the abnormal-exit notice once: stopped, then a wrapper settle of code 1', async () => {
    const { send } = armed({ overlay: true })
    send(spawned(true))
    send(firstMatch(1000))
    send(stoppedAt(20_000))
    await flush()
    expect(notify).not.toHaveBeenCalled()
    send(settled(20_100, 1))
    await flush()
    expect(publishOverlayExitNotice).toHaveBeenCalledTimes(1)
    expect(publishOverlayExitNotice).toHaveBeenCalledWith(expect.anything(), {
      runner: 'steam',
      appName: APP_ID
    })
    expect(notify).toHaveBeenCalledTimes(1)
    send(settled(20_200, 1))
    send(stoppedAt(20_300))
    await jest.advanceTimersByTimeAsync(10_000)
    expect(notify).toHaveBeenCalledTimes(1)
  })

  it('decides once in the reverse order too: the wrapper settles, then the game stops', async () => {
    const { send } = armed({ overlay: true })
    send(spawned(true))
    send(firstMatch(1000))
    send(settled(15_000, 1))
    await flush()
    expect(notify).not.toHaveBeenCalled()
    send(stoppedAt(15_100))
    await flush()
    expect(notify).toHaveBeenCalledTimes(1)
    await jest.advanceTimersByTimeAsync(10_000)
    expect(notify).toHaveBeenCalledTimes(1)
  })

  it('decides on the 3 s grace when no wrapper settle comes', async () => {
    const { send } = armed({ overlay: true })
    send(firstMatch(1000))
    send(stoppedAt(20_000))
    await jest.advanceTimersByTimeAsync(2_999)
    expect(notify).not.toHaveBeenCalled()
    await jest.advanceTimersByTimeAsync(1)
    expect(notify).toHaveBeenCalledTimes(1)
    // A wrapper settle after the decision decides nothing again.
    send(settled(30_000, 1))
    await flush()
    expect(notify).toHaveBeenCalledTimes(1)
  })

  it('unrefs the grace timer so it never holds the loop past stdin EOF', () => {
    const unref = jest.fn()
    const realSetTimeout = global.setTimeout
    const spy = jest.spyOn(global, 'setTimeout').mockImplementation(((
      fn: () => void,
      ms?: number
    ) => {
      const handle = realSetTimeout(fn, ms)
      return Object.assign(handle, { unref })
    }) as unknown as typeof setTimeout)
    const { send } = armed({ overlay: true })
    send(firstMatch(1000))
    send(stoppedAt(20_000))
    expect(unref).toHaveBeenCalledTimes(1)
    spy.mockRestore()
  })

  it('reports nothing for a session of normal length, a clean wrapper exit or a game never seen', async () => {
    const long = armed({ overlay: true })
    long.send(firstMatch(1000))
    long.send(stoppedAt(40_000))
    long.send(settled(40_100, 1))
    await jest.advanceTimersByTimeAsync(5_000)
    const clean = armed({ overlay: true })
    clean.send(firstMatch(1000))
    clean.send(stoppedAt(5_000))
    clean.send(settled(5_100, 0))
    await jest.advanceTimersByTimeAsync(5_000)
    const unseen = armed({ overlay: true })
    unseen.send(stoppedAt(5_000))
    unseen.send(settled(5_100, 1))
    await jest.advanceTimersByTimeAsync(5_000)
    expect(notify).not.toHaveBeenCalled()
  })

  it('still sends the OS notification when the in-app push is refused', async () => {
    jest.mocked(publishOverlayExitNotice).mockRejectedValue(new Error('no'))
    const warn = jest.spyOn(logger, 'logWarning').mockImplementation(() => {})
    const { send } = armed({ overlay: true })
    send(firstMatch(1000))
    send(settled(2_000, 1))
    send(stoppedAt(3_000))
    await flush()
    expect(notify).toHaveBeenCalledTimes(1)
    warn.mockRestore()
  })
})

describe('bridge session reactions: the without-Steam arm', () => {
  beforeEach(() => {
    jest.mocked(reportDirectLaunchEarlyExit).mockReset()
    jest.mocked(pushDirectLaunchNotice).mockReset()
    jest.mocked(maybeNotifyDrmModeFailed).mockReset()
    jest.mocked(relogDrmTrace).mockClear()
  })

  it('reports a self-exit within 15 s of the first match', () => {
    const { send, steamGame } = armed({ withoutSteam: true })
    send(spawned(true, 100))
    send(firstMatch(2_000))
    send(stoppedAt(9_000))
    expect(reportDirectLaunchEarlyExit).toHaveBeenCalledTimes(1)
    expect(reportDirectLaunchEarlyExit).toHaveBeenCalledWith(
      steamGame,
      'bridge',
      7_000
    )
    send(stoppedAt(9_100))
    expect(reportDirectLaunchEarlyExit).toHaveBeenCalledTimes(1)
  })

  it('measures from the spawn when no game process was ever matched', () => {
    const { send, steamGame } = armed({ withoutSteam: true })
    send(spawned(true, 100))
    send(stoppedAt(10_000))
    expect(reportDirectLaunchEarlyExit).toHaveBeenCalledWith(
      steamGame,
      'bridge',
      9_900
    )
  })

  it('reports nothing for a long session, a stop that was not its own, or a launch with the arm off', () => {
    const long = armed({ withoutSteam: true })
    long.send(spawned(true, 100))
    long.send(firstMatch(2_000))
    long.send(stoppedAt(17_000))
    const forced = armed({ withoutSteam: true })
    forced.send(spawned(true, 100))
    forced.send(firstMatch(2_000))
    forced.send(stoppedAt(5_000, false))
    const plain = armed({})
    plain.send(spawned(true, 100))
    plain.send(stoppedAt(5_000))
    expect(reportDirectLaunchEarlyExit).not.toHaveBeenCalled()
  })

  it('pushes direct-launch-failed on a launch failure and never marks the app failed', () => {
    const { send, steamGame } = armed({ withoutSteam: true })
    send(failed())
    send(failed('wine-spawn-failed'))
    expect(pushDirectLaunchNotice).toHaveBeenCalledTimes(1)
    expect(pushDirectLaunchNotice).toHaveBeenCalledWith(
      steamGame,
      'direct-launch-failed'
    )
    expect(steamGame.deps.sendFrontendMessage).not.toHaveBeenCalled()
    expect(maybeNotifyDrmModeFailed).not.toHaveBeenCalled()
  })
})

describe('bridge session reactions: the DRM arm and launch failures', () => {
  beforeEach(() => {
    jest.mocked(pushDirectLaunchNotice).mockReset()
    jest.mocked(maybeNotifyDrmModeFailed).mockReset()
    jest.mocked(relogDrmTrace).mockClear()
  })

  it('shows the DRM bottle-stage notice on a launch failure, re-logs the trace and never marks the app failed', () => {
    const { send, steamGame } = armed({ drm: { traceFile: '/t/trace' } })
    send(failed())
    expect(maybeNotifyDrmModeFailed).toHaveBeenCalledTimes(1)
    const [game, step, cause] =
      jest.mocked(maybeNotifyDrmModeFailed).mock.calls[0] ?? []
    expect(game).toBe(steamGame)
    expect(step).toBe('bottle-stage')
    expect(cause).toContain('wine launch failed')
    expect(cause).toContain('wine-launch-failed')
    expect(relogDrmTrace).toHaveBeenCalledTimes(1)
    expect(steamGame.deps.sendFrontendMessage).not.toHaveBeenCalled()
    send(failed())
    expect(maybeNotifyDrmModeFailed).toHaveBeenCalledTimes(1)
  })

  it('leaves a plain launch failure to Rust', () => {
    const { send, steamGame } = armed({ overlay: true })
    send(failed())
    expect(maybeNotifyDrmModeFailed).not.toHaveBeenCalled()
    expect(pushDirectLaunchNotice).not.toHaveBeenCalled()
    expect(steamGame.deps.sendFrontendMessage).not.toHaveBeenCalled()
  })

  it('relogs the trace when a launch with no monitor has its launcher settle', () => {
    const { send } = armed({ drm: { traceFile: '/t/trace' } })
    send(spawned(false))
    send(settled(500, 0))
    expect(relogDrmTrace).toHaveBeenCalledTimes(1)
    send(stoppedAt(900))
    expect(relogDrmTrace).toHaveBeenCalledTimes(1)
  })

  it('does not relog on a launcher settle while a monitor watches the game', () => {
    const { send } = armed({ drm: { traceFile: '/t/trace' } })
    send(spawned(true))
    send(settled(500, 0))
    expect(relogDrmTrace).not.toHaveBeenCalled()
  })
})
