/**
 * The Steamworks Common Redistributables oracle (Phase 90.1, D-14, D-09, SC3): the golden/redist
 * family, recorded from the TypeScript before the Rust `redist.rs` port (90.1-18).
 *
 * Drives the real `downloadSharedRedistDepots` (`depot/sharedRedist.ts`) for one game over a fake HOME:
 *  - the lease (`steamsvc_session_acquire` with `allowLogon`, else `steamsvc_session_acquire_open`, and
 *    `steamcm_session_release`), the game and 228980 appinfo reads, each depot key under owner 228980
 *    and the content servers, through the real session shim over a scripted CM (`steamInstallCm.ts`);
 *  - per declared depot: the manifest summary (`depot_manifest_summary`) naming its installscript, the
 *    select_files job that fetches it, the installscript read, the classification and policy, the
 *    full install job, or on the index fast path the verify_only job, all through the real depot job
 *    registry over a scripted `depot_job_run`. A scripted job writes the depot's files under its
 *    install root as Rust would, so `files.created` holds them; a verify_only job reports the files
 *    that are missing or differ;
 *  - the shared cache index `gamelib-shared-redist-index.json`: the seeded index before (`seed.files`),
 *    the file after (`result.index`), and the temp-then-rename write itself (`result.indexWrites`, the
 *    pid in the temp name spelled `<PID>`).
 *
 * The installscript read (`steamfiles_read_installscript`) is answered from the file on disk, never
 * recorded (the 90-06 rule): a file whose bytes are a committed Rust-recorded fixture
 * (`bridge/__tests__/fixtures/sharedRedists`) answers the entries Rust recorded for it, any other bytes
 * answer "does not parse". The Rust replay reads the same files with `gamelib-steamfiles`.
 *
 * Ops: `downloadSharedRedistDepots` (`input = { gameAppId, optInDepotIds, allowLogon }`),
 * `downloadConcurrent` (two calls for the same cache, started together: FIFO per depot key),
 * `readInstallScript` and `classifySharedRedist` (the vectors the Rust twin of
 * `bridge/sharedRedists.ts` is held to). Every case is tagged `none` (D-09 is not a D-12 gate item).
 *
 * RETIRED (90.1-26): `depot/sharedRedist.ts` is deleted with `depot/` (D-08); the bridge's first-launch redist
 * download rides the steaminstall shim since 90.1-23, so there is no TS left to drive and every case is retired
 * through `retiredCases`. The committed goldens and the MANIFEST stay: `gamelib-steaminstall/tests/golden_redist.rs`
 * replays them against the Rust op, and this test keeps the manifest, the floor and the folder in step with the case
 * list. The case table and the runner that produced the goldens are not kept: to re-record, restore this file from the
 * commit before 90.1-26.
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
const REDIST_FLOOR = 25

/** Every case id the redist family recorded. Each one is retired. */
const REDIST_CASE_IDS: readonly string[] = [
  'redist--aborted-throws',
  'redist--classify-vectors',
  'redist--concurrent-same-cache-fifo',
  'redist--failed-depot-key',
  'redist--failed-full-download',
  'redist--failed-installscript-download',
  'redist--failed-manifest-summary',
  'redist--failed-no-public-manifest',
  'redist--index-cached-script-unparseable',
  'redist--index-corrupt-json-replaced',
  'redist--index-fast-path-verified',
  'redist--index-rmw-keeps-other-entries',
  'redist--index-verify-incomplete-redownloads',
  'redist--installdir-rejected-falls-back',
  'redist--none-declared',
  'redist--offline-logon-refused',
  'redist--offline-no-open-session',
  'redist--ok-declared-directx-vcredist',
  'redist--ok-open-session-reused',
  'redist--opt-in-other-downloaded',
  'redist--policy-skip-other-not-opted-in',
  'redist--read-installscript',
  'redist--skip-installscript-does-not-parse',
  'redist--skip-two-installscripts',
  'redist--skip-unsafe-installscript-path'
]

describe(`steam install oracle: redist`, () => {
  const retired = retiredCases('redist', REDIST_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(REDIST_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(REDIST_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest('redist', REDIST_CASE_IDS, REDIST_FLOOR, MODE)
    assertManifest('redist', REDIST_CASE_IDS, REDIST_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('redist', REDIST_FLOOR)
  })
})
