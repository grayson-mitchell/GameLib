/**
 * The launch gate and the exit settle of the game's bottle (debug orphan-winedevice-stale-claim): a launch of an appId
 * must never start a session in a bottle that a pending exit settle could still end the services of, so the gate asks Rust
 * to cancel a pending settle, and waits for the answer (which holds while a settle reap is running), before the launch body
 * runs. The settle itself is Rust's (96.1-05); the gate's part is the cancel request and the wait.
 */
import { RUST_STEAMBRIDGE_BOTTLE_SETTLE } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as launchBody from '../gameBridgeLaunch'
import * as sessionState from '../gameSessionState'
import { launchBridgeGame } from '../gameBridgeLaunchGate'
import { createBottleSettles } from '../bridgeBottleSettle'
import type { SteamGameHandle } from '../router/steamGameHandle'

const APP = '1297900'

function setup(hold = false) {
  const calls: Array<{ channel: string; arg: unknown }> = []
  let release: (() => void) | undefined
  const rust = {
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      calls.push({ channel, arg: args[0] })
      if (!hold) return Promise.resolve({ cancelled: true })
      return new Promise((resolve) => {
        release = () => resolve({ cancelled: true })
      })
    }) as unknown as RustInvokeDeps['requestRustInvoke']
  }
  const gameSession = {
    bridgeLaunchesInFlight: new Map<string, Promise<boolean>>(),
    bridgeLaunchBottles: new Map<string, { bottle: string }>(),
    bottleSettles: createBottleSettles()
  }
  const handle = {
    appId: APP,
    getGameInfo: () => ({ title: 'Gothic 1 Remake' }),
    deps: { ...rust, steamSession: { gameSession } }
  } as unknown as SteamGameHandle
  return { handle, calls, release: () => release?.() }
}

let body: jest.SpyInstance

beforeEach(() => {
  jest.spyOn(sessionState, 'syncBridgeRunning').mockImplementation(() => {
    return undefined as never
  })
  body = jest.spyOn(launchBody, 'launchBridgeGameBody').mockResolvedValue(true)
})
afterEach(() => {
  jest.restoreAllMocks()
})

describe('launchBridgeGame and a pending exit settle', () => {
  it('asks Rust to cancel this app’s settle before the body runs, and then runs the body', async () => {
    const { handle, calls } = setup()

    await expect(launchBridgeGame(handle)).resolves.toBe(true)

    expect(calls).toEqual([
      {
        channel: RUST_STEAMBRIDGE_BOTTLE_SETTLE,
        arg: { action: 'cancel', appId: APP }
      }
    ])
    expect(body).toHaveBeenCalledTimes(1)
  })

  it('a settle already reaping holds the cancel, so the body waits for it before it starts a session in the bottle', async () => {
    const { handle, calls, release } = setup(true)

    const launched = launchBridgeGame(handle)
    for (let i = 0; i < 20; i += 1) await Promise.resolve()
    expect(calls).toHaveLength(1)
    expect(body).not.toHaveBeenCalled()

    release()
    await expect(launched).resolves.toBe(true)
    expect(body).toHaveBeenCalledTimes(1)
  })

  it('a cancel Rust refuses never blocks the launch', async () => {
    const { handle } = setup()
    ;(handle.deps as { requestRustInvoke: unknown }).requestRustInvoke = () =>
      Promise.reject(new Error('steambridge:not-ready'))

    await expect(launchBridgeGame(handle)).resolves.toBe(true)
    expect(body).toHaveBeenCalledTimes(1)
  })
})
