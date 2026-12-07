/**
 * The Steam token oracle (90-01, D-14, D-10): the refresh-token read cache the Rust token source
 * (90-07) must reproduce, recorded from the real TypeScript before any port existed.
 *
 * RETIRED (90-19): the TypeScript Steam slot store (`SidecarKeyringTokenStore`, the Steam slot store with its
 * process-lifetime success cache, in-flight dedupe, 120 s failure memo and epoch invalidation) is deleted: the Steam
 * refresh token is Rust's (`gamelib-steamsvc` `CachedToken`, T-90-49) and never crosses to TypeScript, so there is no
 * TypeScript left to drive. Every case is retired through `retiredCases`. The 27 committed goldens and the MANIFEST
 * stay: `gamelib-steamsvc/tests` (`golden/token`) replays them against the Rust token source, and this test keeps the
 * manifest, the floor and the folder in step with the case list. The case table and the runner that produced the
 * goldens are not kept: to re-record, restore this file from the commit before 90-19.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamSvcGoldenMode,
  syncManifest
} from 'backend/testUtils/steamServicesOracle/harness'

const FAMILY = 'token'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
export const TOKEN_FLOOR = 27

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'token--absent-cached',
  'token--absent-read',
  'token--clear-clears-failure-memo',
  'token--clear-then-read',
  'token--concurrent-readers-failure-one-read',
  'token--concurrent-readers-one-read',
  'token--epoch-invalidation-drops-inflight',
  'token--epoch-invalidation-inflight-failure-arms-no-memo',
  'token--epoch-invalidation-new-read-does-not-join',
  'token--failed-clear-leaves-invalidated',
  'token--failed-write-leaves-invalidated',
  'token--failure-memo-exact-boundary',
  'token--failure-memo-expired',
  'token--failure-memo-inside-window',
  'token--failure-memo-keeps-unavailable-reason',
  'token--failure-memo-one-ms-before-expiry',
  'token--failure-then-recovery-cached',
  'token--invalidate-drops-failure-memo',
  'token--invalidate-drops-success-cache',
  'token--present-read',
  'token--rustinvoke-timeout-is-timeout',
  'token--success-cached',
  'token--unknown-slot-is-unavailable',
  'token--unreadable-timeout',
  'token--unreadable-unavailable',
  'token--write-clears-failure-memo',
  'token--write-then-read'
]

describe('steam services oracle: token', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(TOKEN_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, TOKEN_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, TOKEN_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, TOKEN_FLOOR)
  })
})
