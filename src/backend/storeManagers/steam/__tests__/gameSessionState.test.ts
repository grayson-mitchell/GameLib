import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import { createSteamLibraryState } from '../state'
import {
  clearBridgeFailedThisSession,
  createSteamGameSessionState,
  markBridgeFailedThisSession,
  syncBridgeRunning
} from '../gameSessionState'
import * as logger from 'backend/logger'

/**
 * 66.3-13 (D-05): the per-session game maps are one boot-owned instance, not module state, so each
 * case builds its own and no reset hook exists.
 */
describe('createSteamGameSessionState', () => {
  it('marks, queries and clears a bridge failure per appId through the owner, and the mirror holds each answer', async () => {
    const fake = createSteamLibShimFake()
    const steamSession = { libraryState: createSteamLibraryState() }
    const deps = { requestRustInvoke: fake.requestRustInvoke, steamSession }
    const mirror = steamSession.libraryState.library
    expect(mirror.bridgeFailedHas('730')).toBe(false)
    await markBridgeFailedThisSession(deps, '730')
    expect(fake.callsOn('steamlib_bridge_failed')[0]?.args).toEqual([
      { appId: '730', op: 'mark' }
    ])
    expect(mirror.bridgeFailedHas('730')).toBe(true)
    expect(mirror.bridgeFailedHas('440')).toBe(false)
    await clearBridgeFailedThisSession(deps, '730')
    expect(fake.callsOn('steamlib_bridge_failed')[1]?.args).toEqual([
      { appId: '730', op: 'clear' }
    ])
    expect(mirror.bridgeFailedHas('730')).toBe(false)
  })

  it('an owner that cannot be reached is logged and the caller carries on, leaving the flag unset', async () => {
    const fake = createSteamLibShimFake()
    fake.reply('steamlib_bridge_failed', () => {
      throw new Error('owner gone')
    })
    const steamSession = { libraryState: createSteamLibraryState() }
    const deps = { requestRustInvoke: fake.requestRustInvoke, steamSession }
    await expect(markBridgeFailedThisSession(deps, '730')).resolves.toBe(
      undefined
    )
    expect(steamSession.libraryState.library.bridgeFailedHas('730')).toBe(false)
  })

  it('isNativeInstallInFlight reflects nativeInstallsInFlight', () => {
    const session = createSteamGameSessionState()
    expect(session.isNativeInstallInFlight('730')).toBe(false)
    session.nativeInstallsInFlight.set('730', {
      promise: Promise.resolve({ status: 'done' }),
      aborted: false
    })
    expect(session.isNativeInstallInFlight('730')).toBe(true)
    session.nativeInstallsInFlight.delete('730')
    expect(session.isNativeInstallInFlight('730')).toBe(false)
  })

  it('two instances never share a map or a set', () => {
    const one = createSteamGameSessionState()
    const two = createSteamGameSessionState()
    one.loggedEmptyGameInfoMisses.add('730')
    one.bridgeLaunchesInFlight.set('730', Promise.resolve(true))
    expect(two.loggedEmptyGameInfoMisses.size).toBe(0)
    expect(two.bridgeLaunchesInFlight.size).toBe(0)
  })

  it("has no bridgeLaunchBottles member: a launched session is Rust's alone (96.2-22)", () => {
    expect(createSteamGameSessionState()).not.toHaveProperty(
      'bridgeLaunchBottles'
    )
  })

  it('every boot gets its own early-cancel registry', () => {
    expect(createSteamGameSessionState().bottleSettles).not.toBe(
      createSteamGameSessionState().bottleSettles
    )
  })
})

/**
 * 90.2-07 (ruling 5), 96.2-22: the owner's TS bridge-running set mirrors the TS head's in-flight table alone (Rust's
 * sessions are the owner's other set, 96.2-10). Each table write is followed by one sync, which sends `set` when the
 * appId is in the table and `clear` when it is not, in the order the table changed, and never throws into the launch
 * path.
 */
describe('syncBridgeRunning (90.2-07)', () => {
  const setup = () => {
    const fake = createSteamLibShimFake()
    const gameSession = createSteamGameSessionState()
    const deps = {
      requestRustInvoke: fake.requestRustInvoke,
      steamSession: { gameSession }
    }
    const ops = () =>
      fake
        .callsOn('steamlib_bridge_running')
        .map((c) => c.args[0] as { appId: string; op: string })
    return { fake, gameSession, deps, ops }
  }

  it('sets while the appId is in flight and clears when it settles', async () => {
    const { gameSession, deps, ops } = setup()
    gameSession.bridgeLaunchesInFlight.set('730', Promise.resolve(true))
    syncBridgeRunning(deps, '730')
    await gameSession.bridgeRunningSync
    gameSession.bridgeLaunchesInFlight.delete('730')
    syncBridgeRunning(deps, '730')
    await gameSession.bridgeRunningSync
    expect(ops()).toEqual([
      { appId: '730', op: 'set' },
      { appId: '730', op: 'clear' }
    ])
  })

  it('with no launch in flight it sends clear for the app, and the owner holds nothing for it', async () => {
    const { gameSession, deps, ops } = setup()
    syncBridgeRunning(deps, '440')
    await gameSession.bridgeRunningSync
    expect(ops()).toEqual([{ appId: '440', op: 'clear' }])
  })

  it('one app in flight does not set another: each appId is read on its own', async () => {
    const { gameSession, deps, ops } = setup()
    gameSession.bridgeLaunchesInFlight.set('730', Promise.resolve(true))
    syncBridgeRunning(deps, '440')
    await gameSession.bridgeRunningSync
    expect(ops()).toEqual([{ appId: '440', op: 'clear' }])
  })

  it('returns before Rust answers and sends one call at a time, in table order', async () => {
    const { fake, gameSession, deps, ops } = setup()
    let release: () => void = () => undefined
    fake.reply(
      'steamlib_bridge_running',
      () =>
        new Promise((resolve) => {
          release = () => resolve({ appId: '730', running: true })
        })
    )
    gameSession.bridgeLaunchesInFlight.set('730', Promise.resolve(true))
    expect(syncBridgeRunning(deps, '730')).toBeUndefined()
    gameSession.bridgeLaunchesInFlight.delete('730')
    syncBridgeRunning(deps, '730')
    await new Promise<void>((resolve) => setImmediate(resolve))
    // The first call is in flight; the second waits for it rather than racing it on another worker thread.
    expect(ops()).toEqual([{ appId: '730', op: 'set' }])
    release()
    await new Promise<void>((resolve) => setImmediate(resolve))
    release()
    await gameSession.bridgeRunningSync
    expect(ops()).toEqual([
      { appId: '730', op: 'set' },
      { appId: '730', op: 'clear' }
    ])
  })

  it('a rejection from Rust is logged, never thrown, and the next sync still goes out', async () => {
    const { fake, gameSession, deps, ops } = setup()
    const warn = jest
      .spyOn(logger, 'logWarning')
      .mockImplementation(() => undefined)
    fake.reply('steamlib_bridge_running', () =>
      Promise.reject(new Error('steamlib_bridge_running:no-owner'))
    )
    gameSession.bridgeLaunchesInFlight.set('730', Promise.resolve(true))
    syncBridgeRunning(deps, '730')
    await expect(gameSession.bridgeRunningSync).resolves.toBeUndefined()
    expect(warn).toHaveBeenCalledTimes(1)
    expect(String(warn.mock.calls[0]?.[0])).toContain(
      'bridge-running set for appId 730'
    )
    fake.reply('steamlib_bridge_running', () => ({
      appId: '730',
      running: false
    }))
    gameSession.bridgeLaunchesInFlight.delete('730')
    syncBridgeRunning(deps, '730')
    await gameSession.bridgeRunningSync
    expect(ops().map((o) => o.op)).toEqual(['set', 'clear'])
    warn.mockRestore()
  })

  it('a session it cannot read is logged and nothing is thrown into the caller', () => {
    const warn = jest
      .spyOn(logger, 'logWarning')
      .mockImplementation(() => undefined)
    const fake = createSteamLibShimFake()
    const deps = {
      requestRustInvoke: fake.requestRustInvoke,
      steamSession: {
        gameSession: {
          bridgeLaunchesInFlight: new Map<string, Promise<boolean>>()
        }
      }
    } as unknown as Parameters<typeof syncBridgeRunning>[0]
    expect(() => syncBridgeRunning(deps, '730')).not.toThrow()
    expect(warn).toHaveBeenCalledTimes(1)
    expect(fake.calls).toEqual([])
    warn.mockRestore()
  })
})
