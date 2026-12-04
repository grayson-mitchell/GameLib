/**
 * The Steam install error oracle (Phase 90.1, D-14, Headline 7, Pitfall 6): the golden/errors
 * family, recorded from the TypeScript before the Rust `errors.rs` port (90.1-11, 90.1-13).
 *
 * The user-facing copy of a failed install is what this family pins. Each case is one or more pure
 * calls, one step per call, input in, answer out:
 *  - op `classifyDepotError` (`depotErrors.ts`): the error in, `{ key, default, params, rendered,
 *    action, classifiedKey, message }` out. `key`, `default` and `params` are the arguments of the
 *    one `i18next.t` call the branch made (the lookup key, its inline default and the interpolation
 *    options), `rendered` is what `t` returned with no catalog loaded, `classifiedKey` is the
 *    classifier's own semantic key and `message` the copy it hands the UI (`rendered`, or
 *    `rendered (<error text>)` for the depot branches).
 *  - ops `isNonRetryableDepotError`, `isDecodeStageError`, `isStallError`: the error in, a boolean
 *    out (the stall marker is the `isStall` / `msSinceProgress` property pair).
 *  - ops `rustFailureToError`, `rustFailuresToDepotFailures`, `rustOutcomeToDepotOutcome`
 *    (`depotRust/errorMap.ts`), `selectPrimaryDepotFailure`, `formatDownloadFailureSummary`
 *    (`depot/outcome.ts`) and `describeDepotFailure` (`depot/planModel.ts`) over real-shaped
 *    failures. An `Error` in an answer is written `{ error: { name, message, props } }`, `props`
 *    being its own enumerable properties (`eresult`, `code`, `status`, `isStall`, ...).
 *
 * An error input is `{ form: 'error', message, props }` (an `Error` with `props` assigned),
 * `{ form: 'string', text }`, `{ form: 'object', value }` (a plain non-`Error` object), or
 * `{ form: 'value', value }` / `{ form: 'undefined' }` for the other thrown values. `i18next.t` is
 * spied (call-through), never mocked.
 * compares.
 *
 * RETIRED (90.1-26): `depotRust/errorMap.ts`, `depot/outcome.ts` and `depot/planModel.ts` are deleted with `depot/`
 * and `depotRust/` (D-08), and `depotErrors.ts` and `depotDecodeErrors.ts` follow by name, so there is no TS left to
 * drive and every case is retired through `retiredCases`. The committed goldens and the MANIFEST stay: `gamelib-
 * steaminstall/tests/golden_errors.rs` replays them against the Rust classification, and this test keeps the manifest,
 * the floor and the folder in step with the case list. The case table and the runner that produced the goldens are not
 * kept: to re-record, restore this file from the commit before 90.1-26.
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
const ERRORS_FLOOR = 53

/** Every case id the errors family recorded. Each one is retired. */
const ERRORS_CASE_IDS: readonly string[] = [
  'errors--classify-cdn-without-status-is-generic',
  'errors--classify-connection-dropped',
  'errors--classify-connection-dropped-string',
  'errors--classify-decode-failed',
  'errors--classify-depot-blocked',
  'errors--classify-depot-blocked-wins-over-network-text',
  'errors--classify-depot-unavailable-eresults',
  'errors--classify-depot-unavailable-plain-object',
  'errors--classify-disk-full',
  'errors--classify-disk-full-wins-over-traversal',
  'errors--classify-eresult-outside-the-set-falls-through',
  'errors--classify-generic',
  'errors--classify-generic-non-error-values',
  'errors--classify-not-signed-in',
  'errors--classify-not-signed-in-wins-over-disk-full',
  'errors--classify-stalled',
  'errors--classify-stalled-minute-rounding',
  'errors--classify-stalled-wins-over-network-text',
  'errors--classify-stalled-without-duration',
  'errors--classify-unsafe-path',
  'errors--classify-unsafe-path-wins-over-sha1',
  'errors--classify-verify-failed',
  'errors--decode-stage-vectors',
  'errors--describe-depot-failure',
  'errors--format-download-failure-summary',
  'errors--non-retryable-vectors',
  'errors--rust-failure-to-error--cdn_http',
  'errors--rust-failure-to-error--decode_failed',
  'errors--rust-failure-to-error--delta_unsupported',
  'errors--rust-failure-to-error--disk_full',
  'errors--rust-failure-to-error--io',
  'errors--rust-failure-to-error--manifest_decode',
  'errors--rust-failure-to-error--manifest_unavailable',
  'errors--rust-failure-to-error--network',
  'errors--rust-failure-to-error--no_content_servers',
  'errors--rust-failure-to-error--not_signed_in',
  'errors--rust-failure-to-error--path_collision',
  'errors--rust-failure-to-error--path_traversal',
  'errors--rust-failure-to-error--sha1_mismatch',
  'errors--rust-failure-to-error--size_mismatch',
  'errors--rust-failure-to-error--stall',
  'errors--rust-failure-to-error--symlink_failed',
  'errors--rust-failure-to-error-fallbacks',
  'errors--rust-failures-to-depot-failures',
  'errors--rust-outcome-cancelled',
  'errors--rust-outcome-completed',
  'errors--rust-outcome-error-all-blocked',
  'errors--rust-outcome-error-first-file-wins',
  'errors--rust-outcome-error-no-failures',
  'errors--rust-outcome-error-not-signed-in',
  'errors--rust-outcome-error-stall-wins',
  'errors--select-primary-depot-failure',
  'errors--stall-marker-vectors'
]

describe(`steam install oracle: errors`, () => {
  const retired = retiredCases('errors', ERRORS_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(ERRORS_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(ERRORS_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest('errors', ERRORS_CASE_IDS, ERRORS_FLOOR, MODE)
    assertManifest('errors', ERRORS_CASE_IDS, ERRORS_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('errors', ERRORS_FLOOR)
  })
})
