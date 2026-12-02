/**
 * The Steam QR sign-in oracle (Phase 90, D-14): the the QR sign-in (90-04) golden family.
 *
 * RETIRED (90-17): `userSignIn.ts` QR flow is deleted, so the TypeScript run of every case is retired through `retiredCases`
 * (there is no TypeScript left to drive). The 21 committed goldens and the MANIFEST stay: the Rust replay in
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

const FAMILY = 'signin_qr'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
export const SIGNIN_QR_FLOOR = 21

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'signin_qr--challenge-rotation-reported-once',
  'signin_qr--done-clears-credentials-missing',
  'signin_qr--done-without-account-name-or-steam-id',
  'signin_qr--done-without-username-first',
  'signin_qr--flow-error-status',
  'signin_qr--newer-attempt-after-commit-keeps-account',
  'signin_qr--overlapping-polls-finalise-once',
  'signin_qr--persona-acquire-refused',
  'signin_qr--persona-timeout-fallback',
  'signin_qr--poll-without-start',
  'signin_qr--signout-before-token-write-lands',
  'signin_qr--signout-during-finalise',
  'signin_qr--start-no-flow',
  'signin_qr--start-poll-done',
  'signin_qr--start-rejects',
  'signin_qr--start-twice-cancels-previous',
  'signin_qr--superseded-by-newer',
  'signin_qr--superseded-poll-answers-done-for-newer',
  'signin_qr--three-read-failures-cancel',
  'signin_qr--token-write-fails-still-signs-in',
  'signin_qr--two-read-failures-then-recover'
]

describe('steam services oracle: signin_qr', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(SIGNIN_QR_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, SIGNIN_QR_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, SIGNIN_QR_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, SIGNIN_QR_FLOOR)
  })
})
