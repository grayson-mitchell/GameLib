/**
 * The Steam install plan-build oracle (Phase 90.1, D-14): the golden/plan_build family.
 *
 * Drives the real TypeScript CM half of a depot plan over a scripted Steam CM (`steamInstallCm.ts`)
 * and records every rustInvoke call it makes, in order, as a golden the Rust plan builder (90.1-12,
 * `plan.rs`) replays. The `planBuild` step is the CM half of `downloadSteamDepotsRust`
 * (`depotRust/install.ts`) up to the job, driven through the same exported pieces in the same order:
 * `assertNumericAppId`, the abort check, the `user-install` lease (`steamsvc_session_acquire`, whose
 * reply carries the licence list), the abort check, `buildDepotRefs` (`depot/plan.ts`: appinfo,
 * ownership, DLC appinfo, selection, one key per depot, all through `withPlanBuildRetry`), then
 * `getContentServerHosts` (`depot/contentServers.ts`) when a depot was kept, the abort check, and the
 * lease release. The `prescreen` step is `prescreenBridgeDepots` itself.
 *
 * Pinned here (90.1-RESEARCH Pattern 3, Pitfall 7, Headline 8): `PLAN_BUILD_MAX_ATTEMPTS` 3, the
 * 500 ms pause (recorded as the clock advance in `atMs`), fail-fast on a non-retryable EResult or a
 * timeout, the `plan-retry` lease taken and released between attempts, abort at each step and
 * during the pause, the literal EResult 40 depot skip and the all-skipped throw with eresult 40, and
 * `appinfoRank` from the raw `depotOrder`.
 *
 * Every case runs in a fresh fake HOME (D-20). Keys are synthetic.
 * records, the default compares.
 *
 * RETIRED (90.1-26): `depot/plan.ts` and `depot/contentServers.ts` are deleted with `depot/` (D-08), so there is no TS
 * left to drive and every case is retired through `retiredCases`. The committed goldens and the MANIFEST stay:
 * `gamelib-steaminstall/tests/golden_plan_build.rs` replays them against the Rust plan build, and this test keeps the
 * manifest, the floor and the folder in step with the case list. The case table and the runner that produced the
 * goldens are not kept: to re-record, restore this file from the commit before 90.1-26.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamInstallGoldenMode,
  syncManifest
} from 'backend/testUtils/steamInstallOracle/harness'

const MODE = steamInstallGoldenMode()

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const PLAN_BUILD_FLOOR = 27

/** Every case id the plan_build family recorded. Each one is retired. */
const PLAN_BUILD_CASE_IDS: readonly string[] = [
  'plan_build--abort-before-product-info',
  'plan_build--abort-between-depot-keys',
  'plan_build--abort-during-backoff',
  'plan_build--acf-beta-key-branch',
  'plan_build--all-depots-blocked-throws-40',
  'plan_build--appinfo-rank-7-45-123',
  'plan_build--content-servers-empty',
  'plan_build--depot-key-blocked-40-skipped',
  'plan_build--depot-key-eresult-15-not-skipped',
  'plan_build--explicit-beta-branch',
  'plan_build--fail-fast-non-retryable-eresult',
  'plan_build--fail-fast-timeout',
  'plan_build--lease-refused',
  'plan_build--licences-unreadable',
  'plan_build--no-owned-depots',
  'plan_build--non-numeric-app-id-rejected',
  'plan_build--opt-in-installed-kept',
  'plan_build--opt-in-retired-depots',
  'plan_build--prescreen-lease-refused',
  'plan_build--prescreen-ok-x64',
  'plan_build--prescreen-summary-error',
  'plan_build--retry-all-three-fail',
  'plan_build--retry-attempt-1-fails',
  'plan_build--retry-attempt-2-fails',
  'plan_build--retry-depot-key-fails-once',
  'plan_build--retry-owned-sets-fails-once',
  'plan_build--single-depot-ok'
]

describe(`steam install oracle: plan_build`, () => {
  const retired = retiredCases('plan_build', PLAN_BUILD_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(PLAN_BUILD_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(PLAN_BUILD_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest('plan_build', PLAN_BUILD_CASE_IDS, PLAN_BUILD_FLOOR, MODE)
    assertManifest('plan_build', PLAN_BUILD_CASE_IDS, PLAN_BUILD_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('plan_build', PLAN_BUILD_FLOOR)
  })
})
