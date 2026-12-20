/**
 * `createTestSteamUser` (Phase 90, 90-17, P-01): the consumer-test Steam session is the real `SteamSessionShim` over the given
 * stores, and the inert and mock doubles carry exactly its members. Since 98.3-14 the shim holds no lease, so there is no
 * acquire to script.
 */
import { createTestStores } from '../testServices'
import {
  createInertTestSteamUser,
  createMockSteamUser,
  createTestSteamUser
} from '../testSteamUser'

describe('createTestSteamUser', () => {
  it('is the real shim: isLoggedIn follows the config mirror', () => {
    const stores = createTestStores()
    const steamUser = createTestSteamUser({ stores })
    stores.steam.configStore.delete('isLoggedIn')
    expect(steamUser.isLoggedIn()).toBe(false)
    stores.steam.configStore.set('isLoggedIn', true)
    expect(steamUser.isLoggedIn()).toBe(true)
    stores.steam.configStore.delete('isLoggedIn')
  })

  it('the inert and mock doubles carry exactly the shim members and start signed out', async () => {
    const inert = createInertTestSteamUser()
    expect(Object.keys(inert).sort()).toEqual(
      Object.keys(createMockSteamUser()).sort()
    )
    expect(Object.keys(inert).sort()).toEqual([
      'isLoggedIn',
      'releaseForShutdown'
    ])
    expect(inert.isLoggedIn()).toBe(false)
    await expect(inert.releaseForShutdown()).resolves.toBeUndefined()
  })
})
