/**
 * `createSteamSessionShim` (Phase 90, 90-16, P-01): the surviving TS face of the Steam session. Since 98.3-14 it holds no
 * lease, so what is under test is the config mirror read and the stdin-EOF hook. The session policy itself (token, logon,
 * verdict, fences) is Rust's and is not under test here.
 */
import { createTestStores } from 'backend/testUtils/testServices'
import { createSteamSessionShim } from '../sessionShim'

function makeShim() {
  const stores = createTestStores()
  const shim = createSteamSessionShim({ stores })
  return { shim, stores }
}

describe('createSteamSessionShim', () => {
  it('has exactly the two members left after the lease side went (98.3-14)', () => {
    const { shim } = makeShim()
    expect(Object.keys(shim).sort()).toEqual([
      'isLoggedIn',
      'releaseForShutdown'
    ])
  })

  it('isLoggedIn reads the config mirror synchronously', () => {
    const { shim, stores } = makeShim()
    stores.steam.configStore.delete('isLoggedIn')
    expect(shim.isLoggedIn()).toBe(false)
    stores.steam.configStore.set('isLoggedIn', true)
    expect(shim.isLoggedIn()).toBe(true)
    stores.steam.configStore.delete('isLoggedIn')
  })

  it('releaseForShutdown resolves and holds nothing to drop', async () => {
    const { shim } = makeShim()
    await expect(shim.releaseForShutdown()).resolves.toBeUndefined()
  })
})
