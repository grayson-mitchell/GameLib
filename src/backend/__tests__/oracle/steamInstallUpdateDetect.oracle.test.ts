/**
 * The Steam update-detection oracle (Phase 90.1, D-14): the golden/update_detect family.
 *
 * Drives the real TypeScript update detection (`updateDetection.ts`: `detectSteamUpdates`,
 * `invalidateSteamUpdateState`, `recordSteamUpdateEstimate`) over a fake HOME seeded with native and
 * bridge appmanifests, and records its I/O: the ACF reads, the owner's `steamlib_update_*` calls with
 * their replies, the one batched anonymous PICS read and the Steam-process probe answer. The decision
 * is already Rust (`gamelib-steamlib` `updates.rs`, 89); the owner here is scripted with its semantics
 * (`steamInstallUpdateWorld.ts`).
 *
 * It also records the bridge pre-launch update prompt (`updateLaunchPrompt.ts`
 * `gateBridgeLaunchOnUpdate`), split along user ruling 2: the queue facts only the TS caller holds
 * (a native install in flight, an update already queued, the queue running) are the step's `input`;
 * the decision (`abort-notice` with its message key, `launch`, or `ask` with its title, message and
 * target build) is `result.decision`; the dialog answer and the queue add the TS caller performs are
 * `result.dialog` and `result.queueAdd`; the ack store document is seeded under
 * `seed.stores.steam_update_prompt_ack` and recorded after as `result.ack`. The Rust replay compares
 * the decision and the ack writes only.
 *
 * Every case is tagged `update-badge` (D-12 item 2).
 * the default compares.
 *
 * RETIRED (90.1-26): `updateDetection.ts` and `updateLaunchPrompt.ts` are deleted (D-08; the detection pass and the
 * launch prompt run on the Rust shims since 90.1-23 and 90.1-25), and the shared update world this runner drove them
 * over is deleted with `depot/`, so every case is retired through `retiredCases`. The committed goldens and the
 * MANIFEST stay: `gamelib-steaminstall/tests/golden_update_detect.rs` replays them against the Rust ops, and this test
 * keeps the manifest, the floor and the folder in step with the case list. The case table and the runner that produced
 * the goldens are not kept: to re-record, restore this file (and `steamInstallUpdateWorld.ts`, `steamInstallCm.ts`)
 * from the commit before 90.1-26.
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
const UPDATE_DETECT_FLOOR = 37

/** Every case id the update_detect family recorded. Each one is retired. */
const UPDATE_DETECT_CASE_IDS: readonly string[] = [
  'update_detect--app-ids-filter-and-uninstalled',
  'update_detect--batch-needed-ids-only',
  'update_detect--bridge-and-registered-one-pass',
  'update_detect--bridge-beta-branch',
  'update_detect--bridge-branch-password-gated',
  'update_detect--bridge-current',
  'update_detect--force-bypasses-ttl',
  'update_detect--invalidate',
  'update_detect--invalidate-owner-rejects',
  'update_detect--pics-answer-without-entry',
  'update_detect--pics-asked-again-at-ttl',
  'update_detect--pics-failed',
  'update_detect--pics-not-asked-within-ttl',
  'update_detect--pics-timeout',
  'update_detect--pics-timeout-keeps-prior',
  'update_detect--pics-timeout-prelaunch-bound',
  'update_detect--prompt-aborted-in-flight-ignored',
  'update_detect--prompt-acf-bit4-cleared',
  'update_detect--prompt-ack-for-older-build',
  'update_detect--prompt-ack-for-target-build',
  'update_detect--prompt-answer-dont-ask-again',
  'update_detect--prompt-answer-play-anyway',
  'update_detect--prompt-answer-update-now',
  'update_detect--prompt-current-launches',
  'update_detect--prompt-native-install-in-flight',
  'update_detect--prompt-partial-ledger',
  'update_detect--prompt-pics-timeout-launches',
  'update_detect--prompt-update-queued-queue-paused',
  'update_detect--prompt-update-queued-queue-running',
  'update_detect--record-estimate-survives-a-pass',
  'update_detect--record-estimate-without-state',
  'update_detect--registered-acf-update-pending',
  'update_detect--registered-failure-keeps-prior',
  'update_detect--registered-reached-known-target',
  'update_detect--registered-stale',
  'update_detect--steam-probe-fails',
  'update_detect--steam-running-then-not'
]

describe(`steam install oracle: update_detect`, () => {
  const retired = retiredCases('update_detect', UPDATE_DETECT_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(UPDATE_DETECT_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(UPDATE_DETECT_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(
      'update_detect',
      UPDATE_DETECT_CASE_IDS,
      UPDATE_DETECT_FLOOR,
      MODE
    )
    assertManifest(
      'update_detect',
      UPDATE_DETECT_CASE_IDS,
      UPDATE_DETECT_FLOOR,
      MODE
    )
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('update_detect', UPDATE_DETECT_FLOOR)
  })
})
