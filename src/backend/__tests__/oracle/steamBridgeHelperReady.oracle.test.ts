/**
 * The native helper's readiness machine oracle (Phase 96-05, D-02, SC2): the `helper_ready` golden family the
 * Rust `helper/ready.rs` owner is held to (record before port, 95.3 Pitfall 1).
 *
 * RETIRED (96-17): the TypeScript this oracle drove is gone from the launch. `ensureLaunchHelperReady` is one
 * `steambridge_helper_ensure` call (the wait notice, the offline-by-choice read, the other-session guard and the
 * readiness machine are Rust's), so there is no TS left to record, and the TS run of every case is retired through
 * `retiredCases`. The committed goldens and the MANIFEST stay: `golden_helper_ready.rs` replays them against the Rust
 * readiness machine, and this test keeps the manifest, the floor and the folder in step with the case list. The case
 * table, the scripted runner and the socket rig that produced the goldens are not kept: to re-record, restore this
 * file from the commit before 96-17.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamBridgeGoldenMode,
  syncManifest
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'helper_ready'
const MODE = steamBridgeGoldenMode()

/** The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. */
const HELPER_READY_FLOOR = 27

/** Every case id the family recorded. Each one is retired. */
const HELPER_READY_CASE_IDS: readonly string[] = [
  'helper_ready--accessor-missing-is-steam-client-updated',
  'helper_ready--fallback-identity-after-full-whoami-fails',
  'helper_ready--hello-refused-is-unreachable',
  'helper_ready--helper-exits-before-ready',
  'helper_ready--initflat-failed-entry-is-stopped-and-respawned',
  'helper_ready--no-ready-within-20s-probes-anyway',
  'helper_ready--non-numeric-appid',
  'helper_ready--not-inited-full-and-fallback',
  'helper_ready--not-logged-on-offline-by-choice-launches',
  'helper_ready--not-logged-on-signed-out-holds',
  'helper_ready--not-logged-on-unreadable-launches',
  'helper_ready--offline-flag-skips-loginusers-read',
  'helper_ready--other-session-playing-before-first-spawn',
  'helper_ready--other-session-playing-on-a-hold-respawn',
  'helper_ready--other-session-signed-out-then-clear-settles',
  'helper_ready--pin-outlives-its-wait-is-unpinned',
  'helper_ready--pin-resolved-once-and-handed-to-the-fallback',
  'helper_ready--ready-on-first-probe',
  'helper_ready--reused-identity-only-not-ready-respawns-full',
  'helper_ready--reused-live-entry-no-pin-and-no-guard',
  'helper_ready--steam-not-running-hold-then-ready',
  'helper_ready--steam-not-signed-in-budget-exhausted',
  'helper_ready--two-appids-at-once',
  'helper_ready--unreachable-health-never-answers',
  'helper_ready--unreachable-no-listen',
  'helper_ready--whoami-not-signed-in-holds',
  'helper_ready--whoami-timeout-then-ready'
]

describe('steam bridge oracle: helper_ready', () => {
  const retired = retiredCases(FAMILY, HELPER_READY_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(HELPER_READY_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(HELPER_READY_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, HELPER_READY_CASE_IDS, HELPER_READY_FLOOR, MODE)
    assertManifest(FAMILY, HELPER_READY_CASE_IDS, HELPER_READY_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, HELPER_READY_FLOOR)
  })
})
