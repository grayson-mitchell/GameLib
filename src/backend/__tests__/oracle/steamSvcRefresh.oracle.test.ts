/**
 * The Steam Refresh oracle (Phase 90, D-14, D-06): the Refresh golden family.
 *
 * RETIRED (90-17): the TypeScript Refresh drove its Steam session through `SteamUser`, which is now the lease-table
 * shim (`session/sessionShim.ts`): an acquire is one `steamsvc_session_acquire` and no longer the token read, the
 * `steamcm_session_acquire` and the `steamcm_licenses` the goldens record, so the TypeScript run no longer reproduces
 * them. Every case is retired through `retiredCases` here, a plan ahead of 90-18, which deletes the TypeScript Refresh
 * itself. The 42 committed goldens and the MANIFEST stay: `gamelib-steamsvc/tests` replays them against the Rust
 * Refresh, and this test keeps the manifest, the floor and the folder in step with the case list. The case table and the
 * runner are not kept: to re-record, restore this file from the commit before 90-17.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamSvcGoldenMode,
  syncManifest
} from 'backend/testUtils/steamServicesOracle/harness'

const FAMILY = 'refresh'
const MODE = steamSvcGoldenMode()

/**
 * The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count is
 * the floor.
 */
export const REFRESH_FLOOR = 42

/** Every case id the family recorded. Each one is retired. */
const CASE_IDS: readonly string[] = [
  'refresh--apply-throws-sync-failed',
  'refresh--bottle-installed-map',
  'refresh--bridge-bottle-backfill',
  'refresh--bridge-bottle-backfill-fails-soft',
  'refresh--deferred-no-grant-no-session',
  'refresh--granted-cm-one-native',
  'refresh--inputs-read-fails-sync-failed',
  'refresh--install-in-flight',
  'refresh--known-fix-mac32',
  'refresh--login-grant',
  'refresh--mac-apply-failure-not-a-fallback',
  'refresh--mac-steam-fallback-account-mismatch',
  'refresh--mac-steam-fallback-ambiguous-slot',
  'refresh--mac-steam-fallback-helper-failed',
  'refresh--mac-steam-fallback-helper-missing',
  'refresh--mac-steam-fallback-inputs-read',
  'refresh--mac-steam-fallback-not-logged-on',
  'refresh--mac-steam-fallback-not-macos',
  'refresh--mac-steam-fallback-other-kind',
  'refresh--mac-steam-fallback-parse',
  'refresh--mac-steam-fallback-pics-failed',
  'refresh--mac-steam-fallback-timeout',
  'refresh--mac-steam-fallback-transport',
  'refresh--mac-steam-fallback-without-reason',
  'refresh--mac-steam-no-grant-never-attempted',
  'refresh--mac-steam-no-persisted-steamid',
  'refresh--mac-steam-path-off',
  'refresh--mac-steam-source-ok',
  'refresh--metadata-changed-by-ts-before-apply-skipped',
  'refresh--metadata-new-appid-applied',
  'refresh--metadata-new-appid-written-by-ts-skipped',
  'refresh--metadata-rewritten-equal-still-applied',
  'refresh--metadata-unchanged-applied',
  'refresh--needs-reconcile-after-refresh',
  'refresh--no-steamid',
  'refresh--not-a-rust-lease',
  'refresh--open-session-reused',
  'refresh--owned-apps-failed',
  'refresh--refused-client-not-ready',
  'refresh--refused-logon-rejected',
  'refresh--store-exit-acquires-user-refresh',
  'refresh--transport-failure'
]

describe('steam services oracle: refresh', () => {
  const retired = retiredCases(FAMILY, CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(REFRESH_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, CASE_IDS, REFRESH_FLOOR, MODE)
    assertManifest(FAMILY, CASE_IDS, REFRESH_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, REFRESH_FLOOR)
  })
})
