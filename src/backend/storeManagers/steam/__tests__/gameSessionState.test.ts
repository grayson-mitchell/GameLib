import { createSteamLibShimFake } from 'backend/testUtils/steamLibShimFake'
import { createSteamLibraryState } from '../state'
import {
  createSteamGameSessionState,
  markBridgeFailedThisSession
} from '../gameSessionState'

/**
 * 66.3-13 (D-05): the per-session game maps are one boot-owned instance, not module state, so each
 * case builds its own and no reset hook exists.
 */
describe('createSteamGameSessionState', () => {
  it('marks a bridge failure per appId through the owner, and the mirror holds each answer', async () => {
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
})
