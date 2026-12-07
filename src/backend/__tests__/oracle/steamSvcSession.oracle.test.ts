/**
 * The Steam session-policy oracle (Phase 90, D-14): the SteamUser over RustCmSession (90-04, D-10) golden family.
 *
 * RETIRED (90-17): `SteamUser` and `RustCmSession` is deleted, so the TypeScript run of every case is retired through `retiredCases`
 * (there is no TypeScript left to drive). The 28 committed goldens and the MANIFEST stay: the Rust replay in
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

const FAMILY = 'session'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
export const SESSION_FLOOR = 28

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'session--acquire-ok-healthy',
  'session--acquire-open-none',
  'session--acquire-open-reuse',
  'session--acquire-refused-without-refusal-field',
  'session--acquire-rejects-client-not-ready',
  'session--ensure-connected-closed-acquires',
  'session--ensure-connected-closed-refused',
  'session--ensure-connected-open',
  'session--ensure-connected-status-rejects-acquires',
  'session--licences-rejects-client-not-ready',
  'session--licences-unreadable',
  'session--logon-rejected-credential',
  'session--logon-rejected-credential-by-name',
  'session--logon-rejected-eresult-26',
  'session--logon-rejected-eresult-27',
  'session--logon-rejected-eresult-5',
  'session--logon-rejected-eresult-63',
  'session--logon-rejected-not-credential',
  'session--logon-rejected-without-detail',
  'session--no-lease-unknown',
  'session--not-signed-in',
  'session--shutdown-during-logon',
  'session--shutting-down',
  'session--signout-during-logon',
  'session--token-absent-sets-credentials-missing',
  'session--token-unreadable-timeout',
  'session--two-leases-latest-wins',
  'session--with-token-override'
]

describe('steam services oracle: session', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(SESSION_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, SESSION_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, SESSION_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SESSION_FLOOR)
  })
})
