/**
 * The launch gate and the exit settle of the game's bottle (debug orphan-winedevice-stale-claim): a launch of an appId
 * must never start a session in a bottle that a pending exit settle could still end the services of, so the gate
 * cancels a pending settle, and waits for one that is already running, before the launch body runs.
 */
import { RUST_ENGINE_BOTTLE_REAP_SURVIVORS } from 'common/types/sidecarTransport'
import type { RustInvokeDeps } from 'backend/host/rustInvokeDeps'
import * as launchBody from '../gameBridgeLaunch'
import * as sessionState from '../gameSessionState'
import { launchBridgeGame } from '../gameBridgeLaunchGate'
import {
  BOTTLE_SETTLE_DELAY_MS,
  createBottleSettles
} from '../bridgeBottleSettle'
import type { SteamGameHandle } from '../router/steamGameHandle'

const APP = '1297900'
const BOTTLE = `GameLibSteamBridge-${APP}`
const EMPTY_REPORT = { found: [], terminated: 0, killed: 0, kept: [] }

function setup(hold = false) {
  const reaps: unknown[] = []
  let release: (() => void) | undefined
  const rust = {
    requestRustInvoke: ((channel: string, args: unknown[]) => {
      if (channel === RUST_ENGINE_BOTTLE_REAP_SURVIVORS) reaps.push(args[0])
      if (!hold) return Promise.resolve(EMPTY_REPORT)
      return new Promise((resolve) => {
        release = () => resolve(EMPTY_REPORT)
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
  return { handle, gameSession, rust, reaps, release: () => release?.() }
}

let body: jest.SpyInstance

beforeEach(() => {
  jest.useFakeTimers()
  jest.spyOn(sessionState, 'syncBridgeRunning').mockImplementation(() => {
    return undefined as never
  })
  body = jest.spyOn(launchBody, 'launchBridgeGameBody').mockResolvedValue(true)
})
afterEach(() => {
  jest.useRealTimers()
  jest.restoreAllMocks()
})

describe('launchBridgeGame and a pending exit settle', () => {
  it('with nothing pending the body runs and no reap is asked', async () => {
    const { handle, reaps } = setup()
    await expect(launchBridgeGame(handle)).resolves.toBe(true)
    expect(body).toHaveBeenCalledTimes(1)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS * 2)
    expect(reaps).toEqual([])
  })

  it('a settle still waiting for its delay is cancelled: it never ends the new session, and the body runs', async () => {
    const { handle, gameSession, rust, reaps } = setup()
    gameSession.bottleSettles.schedule(rust, APP, BOTTLE)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS - 1_000)

    await expect(launchBridgeGame(handle)).resolves.toBe(true)
    expect(body).toHaveBeenCalledTimes(1)

    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS * 2)
    expect(reaps).toEqual([])
  })

  it('a settle already reaping finishes before the body starts a session in the bottle', async () => {
    const { handle, gameSession, rust, reaps, release } = setup(true)
    gameSession.bottleSettles.schedule(rust, APP, BOTTLE)
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS)
    expect(reaps).toHaveLength(1)

    const launched = launchBridgeGame(handle)
    await jest.advanceTimersByTimeAsync(50)
    expect(body).not.toHaveBeenCalled()

    release()
    await expect(launched).resolves.toBe(true)
    expect(body).toHaveBeenCalledTimes(1)
  })

  it("another game's settle is not waited on", async () => {
    const { handle, gameSession, rust, reaps } = setup(true)
    gameSession.bottleSettles.schedule(
      rust,
      '206040',
      'GameLibSteamBridge-206040'
    )
    await jest.advanceTimersByTimeAsync(BOTTLE_SETTLE_DELAY_MS)
    expect(reaps).toHaveLength(1)

    await expect(launchBridgeGame(handle)).resolves.toBe(true)
    expect(body).toHaveBeenCalledTimes(1)
  })
})
