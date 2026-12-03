/**
 * The Steam install progress oracle (Phase 90.1, D-14, D-15, Pitfall 1): the golden/progress family,
 * recorded from the TypeScript before the Rust `progress.rs` port (90.1-11, 90.1-13).
 *
 * Each case drives one real `createProgressBridge` (`depotRust/progressBridge.ts`) with a sequence of
 * Rust `JobEvent`s, one step per event:
 *  - step 0, op `createProgressBridge`, input `{ appName, runner, opts }`: the bridge the events feed.
 *  - steps 1..n, op `onEvent`, input the `JobEvent` as the Rust job sends it, `atMs` the time the
 *    event arrived (the bridge's clock). `result` is `{ logs }`, the `backend/logger` lines the event
 *    produced (`warning` and `hostSummary` only log).
 *
 * `emits` are the renderer payloads (`gameStatusUpdate`, `progressUpdate`) exactly as `utils.ts`
 * sends them. `bus` holds the `progressUpdate-<appName>` sidecar-bus events only: they are what keep
 * the 8-minute stall watchdog alive (`installStallWatchdog.ts`), and the Rust progress frame
 * reproduces them one for one. `sendGameStatusUpdate` also mirrors each `gameStatusUpdate` onto the
 * bus, but nothing on the bus consumes it (90.1-RESEARCH A4, measured), so the recorder drops those
 * mirrors and the test asserts each dropped one equals a `gameStatusUpdate` emit. Every case asserts
 * that its `bus` count equals its `progressUpdate` emit count (Pitfall 1).
 *
 *Nothing is mocked at module
 * level; the logger is spied, the clock is the harness's pinned `Date`.
 *
 * RETIRED (90.1-26): `depotRust/progressBridge.ts` is deleted with `depotRust/` (D-08), so there is no TS left to
 * drive and every case is retired through `retiredCases`. The committed goldens and the MANIFEST stay: `gamelib-
 * steaminstall/tests/golden_progress.rs` replays them against the Rust progress fold, and this test keeps the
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
const PROGRESS_FLOOR = 12

/** Every case id the progress family recorded. Each one is retired. */
const PROGRESS_CASE_IDS: readonly string[] = [
  'progress--eta-over-an-hour',
  'progress--first-ms-and-bytes-backwards',
  'progress--install-sequence',
  'progress--log-only-events',
  'progress--percent-cap',
  'progress--progress-total-overrides-planned',
  'progress--rate-and-eta-varied',
  'progress--repair-sequence',
  'progress--repair-wins-over-update',
  'progress--unchanged-counter-resend',
  'progress--update-sequence',
  'progress--zero-total'
]

describe(`steam install oracle: progress`, () => {
  const retired = retiredCases('progress', PROGRESS_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(PROGRESS_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(PROGRESS_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest('progress', PROGRESS_CASE_IDS, PROGRESS_FLOOR, MODE)
    assertManifest('progress', PROGRESS_CASE_IDS, PROGRESS_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('progress', PROGRESS_FLOOR)
  })
})
