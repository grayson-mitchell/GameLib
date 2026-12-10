/**
 * The other-session guard and "Play here" kick oracle (Phase 96-09, D-02 correction, Pitfall 9): the `other_session`
 * golden family the Rust `helper/other_session.rs` owner is held to (record before port, 95.3 Pitfall 1).
 *
 * RETIRED (96-24): the TypeScript this oracle drove is deleted. `otherSessionPlaying.ts` (the guard, the read and the
 * kick) and `playHere.ts` (the Play-here handler body) are gone: the guard and the kick are
 * `gamelib-steambridge`'s `helper/other_session.rs`, and Play here answers the reply's `ok` alone (96-17). There is no
 * TS left to record, so the TS run of every case is retired through `retiredCases`. The committed goldens and the
 * MANIFEST stay: `golden_other_session.rs` replays them against the Rust owner, and this test keeps the manifest, the
 * floor and the folder in step with the case list. The case table, the scripted helper runner and the logger capture
 * that produced the goldens are not kept: to re-record, restore this file from the commit before 96-24.
 */
import {
  assertManifest,
  expectEmptyCasesToFail,
  retiredCases,
  steamBridgeGoldenMode,
  syncManifest
} from 'backend/testUtils/steamBridgeOracle/harness'

const FAMILY = 'other_session'
const MODE = steamBridgeGoldenMode()

/** The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. */
const OTHER_SESSION_FLOOR = 36

/** Every case id the family recorded. Each one is retired. */
const OTHER_SESSION_CASE_IDS: readonly string[] = [
  'other_session--guard-playing-logs-the-refusal',
  'other_session--guard-signed-out-then-clear-settles-and-rereads',
  'other_session--guard-unknown-reason-logged-once',
  'other_session--kick-cleared-missing-is-helper-failed',
  'other_session--kick-cleared',
  'other_session--kick-declined-other-reason-fails',
  'other_session--kick-disabled',
  'other_session--kick-helper-missing',
  'other_session--kick-no-result-line',
  'other_session--kick-nobody-playing-is-already-clear',
  'other_session--kick-not-macos',
  'other_session--kick-run-throws',
  'other_session--kick-signed-out',
  'other_session--kick-still-playing',
  'other_session--kick-unavailable-reason',
  'other_session--play-here-eleven-digits',
  'other_session--play-here-non-string-appid',
  'other_session--play-here-valid-appid-cleared',
  'other_session--play-here-valid-appid-still-playing',
  'other_session--read-blank-stdout',
  'other_session--read-clear',
  'other_session--read-disabled-by-env',
  'other_session--read-empty-stdout',
  'other_session--read-helper-missing',
  'other_session--read-json-non-object-last-line',
  'other_session--read-no-result-line-logs-stderr-tail',
  'other_session--read-non-json-last-line',
  'other_session--read-not-macos',
  'other_session--read-playing-app-zero-is-null',
  'other_session--read-playing-with-app',
  'other_session--read-result-not-ok',
  'other_session--read-run-throws',
  'other_session--read-signed-out',
  'other_session--read-timed-out-code-null',
  'other_session--read-unavailable-with-reason',
  'other_session--read-unknown-playing-value'
]

describe('steam bridge oracle: other_session', () => {
  const retired = retiredCases(FAMILY, OTHER_SESSION_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(OTHER_SESSION_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(OTHER_SESSION_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(FAMILY, OTHER_SESSION_CASE_IDS, OTHER_SESSION_FLOOR, MODE)
    assertManifest(FAMILY, OTHER_SESSION_CASE_IDS, OTHER_SESSION_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail(FAMILY, OTHER_SESSION_FLOOR)
  })
})
