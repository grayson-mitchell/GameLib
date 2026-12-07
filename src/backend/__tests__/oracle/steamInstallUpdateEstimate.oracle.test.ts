/**
 * The Steam update-estimate oracle (Phase 90.1, D-14): the golden/update_estimate family.
 *
 * Drives the real TypeScript reads behind the update badge's size and the install dialog's opt-in
 * DLC rows over a fake HOME seeded with a bridge install (a per-game bottle and its appmanifest):
 *
 * - `resolveBridgeUpdateContext` and `estimateBridgeUpdate` (`depotRust/updateEstimate.ts`): the
 *   lease, the plan build's CM reads, the content servers and one `depot_manifest_summary`, then
 *   the estimate recorded on the owner (`steamlib_update_set_estimate`). The 60 s bound
 *   (`ESTIMATE_TIMEOUT_MS`) is driven from the fake clock.
 * - `getSteamOptInDlc` (`optInDlc.ts`): the anonymous read first, a session that is already open
 *   second (`steamsvc_session_acquire_open`, which never logs on), ownership `null` without one.
 * - `getSteamUpdateInfo` (`updateInfo.ts`): the cached state, a registered ACF unchanged versus
 *   re-detected, the estimate on a click (`computeSize`) and the free bytes beside it.
 *
 * Every key is synthetic and every job id `<UUID-n>`. Every case is tagged `update-badge` (D-12
 * item 2; the bridge half is ported in 95).
 * compares.
 *
 * RETIRED (90.1-26): `depotRust/updateEstimate.ts`, `optInDlc.ts` and `updateInfo.ts` are deleted (D-08), so there is
 * no TS left to drive and every case is retired through `retiredCases`. The committed goldens and the MANIFEST stay:
 * `gamelib-steaminstall/tests/golden_update_estimate.rs` replays them against the Rust op, and this test keeps the
 * manifest, the floor and the folder in step with the case list. The case table, the runner and the shared update
 * world that produced the goldens are not kept: to re-record, restore this file (and `steamInstallUpdateWorld.ts`,
 * `steamInstallCm.ts`) from the commit before 90.1-26.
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
const UPDATE_ESTIMATE_FLOOR = 22

/** Every case id the update_estimate family recorded. Each one is retired. */
const UPDATE_ESTIMATE_CASE_IDS: readonly string[] = [
  'update_estimate--context-bridge',
  'update_estimate--context-manifest-unreadable',
  'update_estimate--context-registered-has-none',
  'update_estimate--estimate-no-bridge-install',
  'update_estimate--estimate-ok',
  'update_estimate--estimate-old-manifest-missing-and-new-depot',
  'update_estimate--estimate-opt-in-dlc-installed',
  'update_estimate--estimate-sign-in-unavailable',
  'update_estimate--estimate-summary-error',
  'update_estimate--estimate-timeout',
  'update_estimate--info-cached-bridge-with-estimate',
  'update_estimate--info-compute-size-error',
  'update_estimate--info-compute-size-on-click',
  'update_estimate--info-nothing-cached-detects',
  'update_estimate--info-registered-acf-changed-redetects',
  'update_estimate--info-registered-acf-unchanged',
  'update_estimate--opt-in-anonymous-fails-no-session',
  'update_estimate--opt-in-anonymous-no-session',
  'update_estimate--opt-in-anonymous-with-open-session',
  'update_estimate--opt-in-open-session-second',
  'update_estimate--opt-in-public-only-no-session',
  'update_estimate--opt-in-windows-build-not-installed'
]

describe(`steam install oracle: update_estimate`, () => {
  const retired = retiredCases(
    'update_estimate',
    UPDATE_ESTIMATE_CASE_IDS,
    MODE
  )

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(UPDATE_ESTIMATE_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(UPDATE_ESTIMATE_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(
      'update_estimate',
      UPDATE_ESTIMATE_CASE_IDS,
      UPDATE_ESTIMATE_FLOOR,
      MODE
    )
    assertManifest(
      'update_estimate',
      UPDATE_ESTIMATE_CASE_IDS,
      UPDATE_ESTIMATE_FLOOR,
      MODE
    )
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('update_estimate', UPDATE_ESTIMATE_FLOOR)
  })
})
