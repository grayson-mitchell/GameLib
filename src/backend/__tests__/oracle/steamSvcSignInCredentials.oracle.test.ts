/**
 * The Steam credentials sign-in oracle (Phase 90, D-14): the the credentials sign-in (90-04) golden family.
 *
 * RETIRED (90-17): `userSignIn.ts` credentials flow is deleted, so the TypeScript run of every case is retired through `retiredCases`
 * (there is no TypeScript left to drive). The 26 committed goldens and the MANIFEST stay: the Rust replay in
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

const FAMILY = 'signin_credentials'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
export const SIGNIN_CREDENTIALS_FLOOR = 26

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'signin_credentials--guard-code-normalised',
  'signin_credentials--guard-done-finalises',
  'signin_credentials--guard-expired',
  'signin_credentials--guard-failed',
  'signin_credentials--guard-required-approve-only',
  'signin_credentials--guard-required-device',
  'signin_credentials--guard-required-email',
  'signin_credentials--guard-required-unknown-type',
  'signin_credentials--guard-submit-overlapping-poll',
  'signin_credentials--guard-unknown-flow',
  'signin_credentials--guard-wrong-code-65',
  'signin_credentials--guard-wrong-code-88',
  'signin_credentials--no-guard-waiting-then-settle',
  'signin_credentials--overlapping-polls-finalise-once',
  'signin_credentials--persona-fallback-steam-user',
  'signin_credentials--persona-timeout-fallback',
  'signin_credentials--poll-done-without-username-first',
  'signin_credentials--poll-error-status',
  'signin_credentials--poll-three-read-failures-cancel',
  'signin_credentials--poll-without-start',
  'signin_credentials--settle-flow-error',
  'signin_credentials--settle-three-read-failures-cancel',
  'signin_credentials--settle-timeout',
  'signin_credentials--signout-before-userdata',
  'signin_credentials--start-error',
  'signin_credentials--start-twice-cancels-previous'
]

describe('steam services oracle: signin_credentials', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(SIGNIN_CREDENTIALS_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, SIGNIN_CREDENTIALS_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, SIGNIN_CREDENTIALS_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SIGNIN_CREDENTIALS_FLOOR)
  })
})
