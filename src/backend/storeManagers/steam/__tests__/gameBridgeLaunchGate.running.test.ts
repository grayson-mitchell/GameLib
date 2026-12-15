/**
 * 96.2-22: a bridged Play's TS state is the in-flight join only. The gate reports it to the owner's bridge-running set
 * (`steamlib_bridge_running`): `set` when the join starts, `clear` when it settles, from the in-flight table alone, and a
 * concurrent second Play joins (G26) and sends nothing new. Rust's sessions are the owner's other set (96.2-10).
 */
import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import * as launchBody from '../gameBridgeLaunch'
import { createSteamGameSessionState } from '../gameSessionState'
import { launchBridgeGame } from '../gameBridgeLaunchGate'
import type { SteamGameHandle } from '../router/steamGameHandle'

jest.mock('backend/dialog/dialog', () => ({ notify: jest.fn() }))

const APP = '206060'

function setup() {
  const fake = createSteamLibShimFake()
  const gameSession = createSteamGameSessionState()
  const handle = {
    appId: APP,
    getGameInfo: () => ({ title: 'Gothic 1 Remake' }),
    deps: {
      requestRustInvoke: fake.requestRustInvoke,
      steamSession: { gameSession }
    }
  } as unknown as SteamGameHandle
  const ops = () =>
    fake
      .callsOn('steamlib_bridge_running')
      .map((c) => c.args[0] as { appId: string; op: string })
  return { handle, gameSession, ops }
}

afterEach(() => {
  jest.restoreAllMocks()
})

describe('launchBridgeGame reports the in-flight join to the owner (96.2-22)', () => {
  it('sets when the join starts, clears when it settles, and a second Play joins without sending anything', async () => {
    const { handle, gameSession, ops } = setup()
    let finish: (started: boolean) => void = () => undefined
    jest.spyOn(launchBody, 'launchBridgeGameBody').mockReturnValue(
      new Promise<boolean>((resolve) => {
        finish = resolve
      })
    )

    const first = launchBridgeGame(handle)
    const second = launchBridgeGame(handle)
    expect(second).toBe(first)
    await gameSession.bridgeRunningSync
    expect(gameSession.bridgeLaunchesInFlight.has(APP)).toBe(true)
    expect(ops()).toEqual([{ appId: APP, op: 'set' }])

    // Let the early cancel answer and the body start before the launch settles.
    for (let i = 0; i < 20; i += 1) await Promise.resolve()
    finish(true)
    await expect(first).resolves.toBe(true)
    for (let i = 0; i < 20; i += 1) await Promise.resolve()
    await gameSession.bridgeRunningSync
    expect(gameSession.bridgeLaunchesInFlight.size).toBe(0)
    expect(ops()).toEqual([
      { appId: APP, op: 'set' },
      { appId: APP, op: 'clear' }
    ])
  })
})
