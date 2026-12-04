/**
 * The Steam install job oracle (Phase 90.1, D-14): the golden/install_job and golden/bridge_job
 * families.
 *
 * golden/install_job records what `gamelib-depot` receives and how its answer maps back, for the
 * Rust `job.rs` (90.1-12):
 *  - `buildDepotJob` (`depotRust/jobBuilder.ts`) JSON for each `RustJobMode`, the collision order
 *    (`orderRefsForCollisions` over depot ids whose string and numeric orders differ, Headline 8),
 *    the host mapping (`toRustHosts`, `httpsSupport`, the widened `useTokenAuth` gate) and an update's
 *    finalize spec (`allowFullOwnership`, `betaKey`, `fromManifest` from `oldGidByDepot`, retired
 *    depots). These steps call no Rust.
 *  - `downloadSteamDepotsRust` (`depotRust/install.ts`) over a scripted CM and a scripted
 *    `depot_job_run` / `depot_finalize`: done (with one manifest request code asked for mid-job),
 *    a classified error, cancelled, the `skippedDepots` rule, the zero-depot finalize (done, and
 *    cancelled over an installed manifest), an abort raced against a committed update (done) and
 *    against a finished job (cancelled, D-UAT-09), and a refused lease.
 *
 * golden/bridge_job records the bridge-side job entry points 90.1-18 ports (`bridge_ops.rs`):
 * `downloadSteamDepotsRust` as the bridge update with a delta (the planning and committing contexts),
 * `verifyInstalledDepotsRust`, `downloadSelectedDepotFilesRust` and `resumeVerifyRust`.
 *
 * A job's own Rust work is scripted: `depot_job_run` answers from the case, and while it "runs" the
 * case may call back the way the shell's host does (a manifest request code through the job's
 * registered refresher, job events through the registry) or abort. Every key is synthetic
 * (T-90.1-11) and every `randomUUID` job id records as `<UUID-n>`. Every case runs in a fresh fake
 * HOME (D-20).
 *
 * RETIRED (90.1-26): `depotRust/` (the job builder, the install, verify and secondary jobs) and `depot/plan.ts` are
 * deleted (D-08), so there is no TS left to drive and every case of both families is retired through `retiredCases`.
 * The committed goldens and the MANIFESTs stay: `gamelib-steaminstall/tests/golden_install_job.rs` and
 * `golden_bridge_job.rs` replay them against the Rust jobs, and this test keeps each manifest, floor and folder in
 * step with its case list. The case tables and the runner that produced the goldens are not kept: to re-record,
 * restore this file from the commit before 90.1-26.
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
const INSTALL_JOB_FLOOR = 15

/** Every case id the install_job family recorded. Each one is retired. */
const INSTALL_JOB_CASE_IDS: readonly string[] = [
  'install_job--abort-raced-committed-update',
  'install_job--abort-raced-finished-job',
  'install_job--job-host-mapping',
  'install_job--job-mode-select-files',
  'install_job--job-mode-verify-only',
  'install_job--job-ref-order-collisions',
  'install_job--job-update-finalize-spec',
  'install_job--lease-refused',
  'install_job--outcome-cancelled',
  'install_job--outcome-done',
  'install_job--outcome-error-classified',
  'install_job--skipped-depots-all-manifest-level',
  'install_job--skipped-depots-key-and-manifest',
  'install_job--zero-depot-finalize-cancelled-preserved',
  'install_job--zero-depot-finalize-done'
]

/** The floor the test itself carries (82 D-05); the recorded count is the floor. */
const BRIDGE_JOB_FLOOR = 8

/** Every case id the bridge_job family recorded. Each one is retired. */
const BRIDGE_JOB_CASE_IDS: readonly string[] = [
  'bridge_job--resume-verify',
  'bridge_job--resume-verify-failed-before-finalize',
  'bridge_job--select-files-ok',
  'bridge_job--select-files-path-outside-refused',
  'bridge_job--update-delta',
  'bridge_job--verify-clean',
  'bridge_job--verify-damaged',
  'bridge_job--verify-missing-manifest'
]

describe(`steam install oracle: install_job`, () => {
  const retired = retiredCases('install_job', INSTALL_JOB_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(INSTALL_JOB_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(INSTALL_JOB_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest('install_job', INSTALL_JOB_CASE_IDS, INSTALL_JOB_FLOOR, MODE)
    assertManifest('install_job', INSTALL_JOB_CASE_IDS, INSTALL_JOB_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('install_job', INSTALL_JOB_FLOOR)
  })
})

describe(`steam install oracle: bridge_job`, () => {
  const retired = retiredCases('bridge_job', BRIDGE_JOB_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(BRIDGE_JOB_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(BRIDGE_JOB_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest('bridge_job', BRIDGE_JOB_CASE_IDS, BRIDGE_JOB_FLOOR, MODE)
    assertManifest('bridge_job', BRIDGE_JOB_CASE_IDS, BRIDGE_JOB_FLOOR, MODE)
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('bridge_job', BRIDGE_JOB_FLOOR)
  })
})
