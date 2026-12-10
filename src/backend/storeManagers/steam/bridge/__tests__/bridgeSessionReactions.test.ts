import { relogDrmTrace } from '../../gameDrmLaunch'
import { createSteamGameSessionState } from '../../gameSessionState'
import type { SteamGameHandle } from '../../router/steamGameHandle'
import {
  bindBridgeSessionGeneration,
  expectBridgeSessionReactions,
  registerBridgeSessionEvents
} from '../bridgeSessionReactions'
import * as logger from 'backend/logger'

jest.mock('../../gameDrmLaunch', () => ({
  ...jest.requireActual('../../gameDrmLaunch'),
  relogDrmTrace: jest.fn()
}))

type Listener = (event: unknown, ...args: unknown[]) => void

const APP_ID = '206060'

function setup() {
  const session = createSteamGameSessionState()
  const steamGame = {
    appId: APP_ID,
    deps: { steamSession: { gameSession: session } }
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
