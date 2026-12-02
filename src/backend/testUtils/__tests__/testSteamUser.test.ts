/**
 * `createTestSteamUser` (Phase 90, 90-17, P-01): the consumer-test Steam session is the real `SteamSessionShim` over a
 * scripted rustInvoke. A depot acquire reaches Rust as one `steamsvc_session_acquire`, and the client the depot code
 * then reads (`getDepotClient`) is the lease the reply carried.
 */
import { getDepotClient } from 'backend/storeManagers/steam/depot/plan'
import { createTestStores } from '../testServices'
import {
  createInertTestSteamUser,
  createMockSteamUser,
  createTestSteamUser
} from '../testSteamUser'

const STEAM_ID = '76561190000000001'

describe('createTestSteamUser', () => {
  it('acquires over one steamsvc_session_acquire and hands the depot code the lease client', async () => {
    const calls: Array<{ channel: string; args: unknown[] }> = []
    const steamUser = createTestSteamUser({
      stores: createTestStores(),
      rustInvoke: {
        requestRustInvoke: ((channel: string, args: unknown[]) => {
          calls.push({ channel, args })
          return Promise.resolve(
            channel === 'steamsvc_session_acquire'
              ? {
                  ok: true,
                  leaseId: 7,
                  steamId: STEAM_ID,
                  licenses: [{ package_id: 10 }]
                }
              : { ok: true }
          )
        }) as never
      }
    })

    const lease = await steamUser.acquireAuthenticated({
      reason: 'user-install',
      appName: '440'
    })

    expect(lease.ok).toBe(true)
    expect(calls.map((c) => c.channel)).toEqual(['steamsvc_session_acquire'])
    expect(getDepotClient(steamUser)).toBe(steamUser.getClient())
    if (lease.ok) lease.release()
    expect(calls.map((c) => c.channel)).toEqual([
      'steamsvc_session_acquire',
      'steamcm_session_release'
    ])
  })

  it('fails an acquire with client-not-ready when the test wires no rustInvoke', async () => {
    const steamUser = createTestSteamUser({ stores: createTestStores() })
    await expect(
      steamUser.acquireAuthenticated({
        reason: 'user-install',
        appName: '440'
      })
    ).resolves.toEqual({ ok: false, reason: 'client-not-ready' })
  })

  it('the inert and mock doubles carry exactly the shim members and refuse every acquire', async () => {
    const inert = createInertTestSteamUser()
    expect(Object.keys(inert).sort()).toEqual(
      Object.keys(createMockSteamUser()).sort()
    )
    expect(inert.getClient()).toBeNull()
    expect(inert.isLoggedIn()).toBe(false)
    await expect(inert.acquireOpenAuthenticated('user-install')).resolves.toBe(
      null
    )
  })
})
