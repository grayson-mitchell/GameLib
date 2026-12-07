/**
 * The Steam sign-out oracle (Phase 90, D-14): the the Steam sign-out (90-04) golden family.
 *
 * RETIRED (90-17): `SteamUser.logout` is deleted, so the TypeScript run of every case is retired through `retiredCases`
 * (there is no TypeScript left to drive). The 6 committed goldens and the MANIFEST stay: the Rust replay in
 * `src-tauri/crates/gamelib-steamsvc/tests` keeps checking the port against them, and this test keeps the manifest, the
 * floor and the folder in step with the case list. The case table and the runner that produced the goldens are not
 * kept: to re-record, restore this file from the commit before 90-17.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamSvcGoldenMode,
  syncManifest
} from 'backend/testUtils/steamServicesOracle/harness'

const FAMILY = 'signout'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
export const SIGNOUT_FLOOR = 6

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'signout--already-signed-out',
  'signout--clear-token-fails',
  'signout--clears-credentials-missing',
  'signout--rust-logout-rejects',
  'signout--signed-in-with-lease',
  'signout--then-acquire-refused'
]

describe('steam services oracle: signout', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(SIGNOUT_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, SIGNOUT_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, SIGNOUT_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SIGNOUT_FLOOR)
  })
})
