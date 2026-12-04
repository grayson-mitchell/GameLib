/**
 * The Steam resume and cancel-delete oracle (Phase 90.1, D-14, D-12 item 3): the golden/resume_cancel
 * family, recorded from the TypeScript before the Rust `resume.rs`, `cancel_delete.rs` and
 * `queue_head.rs` ports (90.1-16).
 *
 *  - op `resumeInterruptedSteamInstall` (`library/resume.ts`), input `{ appId }`: the pending flag
 *    cleared, the target located from the on-disk ACF, one `verify_only` job (never a re-download)
 *    that writes the ACF itself, or the honest-empty `depot_finalize` when the installdir is unsafe
 *    or the verify fails, then the install poll. A missing target skips straight to the poll.
 *    RETIRED (90.1-22): `library/resume.ts` is deleted (D-08); the install route shell's resume
 *    pre-step sends `steaminstall_resume`. Its five cases are retired through `retiredCases`: their
 *    goldens stay committed for the Rust replay (`resume.rs`), and the manifest still counts them.
 *    The runner step and case builder that recorded them are not kept: to re-record, restore this
 *    file from the commit before 90.1-22.
 *  - op `deleteCancelledSteamInstall` (`cancelDelete.ts`), input `{ appId }`: the partial tree, the
 *    manifest and its `.tmp` removed (recorded under `files.removed`), the breadcrumb cleared and the
 *    progress zeroed; and every refusal (Pitfall 5, T-90.1-13), each with an empty `files.removed`:
 *    installed when the job started, a manifest that reports installed or does not parse (WR-07),
 *    the root changed since the safety check (WR-09), a target outside `collectAllowedRoots`, an
 *    unsafe or incomplete breadcrumb, and every `safety_check_removal` refusal reply.
 *  - op `steamQueueHeadAlreadyInstalled` (`queueHeadRevalidation.ts`), input `{ appId, params }`.
 *  - op `getSteamResumeBreadcrumbAppIds` (`library/resumeBreadcrumbs.ts`) over a seeded library.
 *
 * Every case drives the real code over the installing world of `steamInstallFlowWorld.ts` in a fresh
 * fake HOME (D-20); `safety_*` is scripted, never real (T-90.1-14), and the only files removed are
 * the profile's.
 *
 * RETIRED (90.1-26): `cancelDelete.ts`, `queueHeadRevalidation.ts` and `library/resumeBreadcrumbs.ts` are deleted
 * (D-08; the route shell sends the steaminstall ops since 90.1-22 and 90.1-25), and the installing world this runner
 * drove them over is deleted with `depot/`, so every remaining case is retired through `retiredCases`. The committed
 * goldens and the MANIFEST stay: `gamelib-steaminstall/tests/golden_resume_cancel.rs` replays them against the Rust
 * ops, and this test keeps the manifest, the floor and the folder in step with the case list. The case table and the
 * runner that produced the goldens are not kept: to re-record, restore this file (and `steamInstallFlowWorld.ts`,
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
const RESUME_CANCEL_FLOOR = 32

/** Every case id the resume_cancel family recorded. Each one is retired. */
const RESUME_CANCEL_CASE_IDS: readonly string[] = [
  'resume_cancel--breadcrumb-app-ids',
  'resume_cancel--cancel-delete-conflict-check-failed-keeps-tree',
  'resume_cancel--cancel-delete-partial',
  'resume_cancel--cancel-delete-shared-installdir-keeps-tree',
  'resume_cancel--cancel-refuses-breadcrumb-incomplete',
  'resume_cancel--cancel-refuses-changed-since-check',
  'resume_cancel--cancel-refuses-installed-at-start',
  'resume_cancel--cancel-refuses-invalid-appid',
  'resume_cancel--cancel-refuses-manifest-installed',
  'resume_cancel--cancel-refuses-manifest-unparseable',
  'resume_cancel--cancel-refuses-not-pending',
  'resume_cancel--cancel-refuses-root-outside-allowed',
  'resume_cancel--cancel-refuses-unsafe-installdir',
  'resume_cancel--cancel-safety-malformed-reply',
  'resume_cancel--cancel-safety-no-inside-known-install',
  'resume_cancel--cancel-safety-no-is-protected-root',
  'resume_cancel--cancel-safety-no-nested-known-install',
  'resume_cancel--cancel-safety-no-outside-trust-root',
  'resume_cancel--cancel-safety-rejected',
  'resume_cancel--cancel-safety-unknown-canonicalize-failed',
  'resume_cancel--cancel-safety-unknown-known-installs-unreadable',
  'resume_cancel--queue-head-installed-clears-breadcrumb',
  'resume_cancel--queue-head-not-installed',
  'resume_cancel--queue-head-registered-path',
  'resume_cancel--queue-head-unreadable-manifest',
  'resume_cancel--queue-head-unregistered-path',
  'resume_cancel--queue-head-update-required',
  'resume_cancel--resume-finalize-preserves-installed',
  'resume_cancel--resume-missing-target',
  'resume_cancel--resume-unsafe-installdir',
  'resume_cancel--resume-verify-and-finalize',
  'resume_cancel--resume-verify-failed-honest-finalize'
]

describe(`steam install oracle: resume_cancel`, () => {
  const retired = retiredCases('resume_cancel', RESUME_CANCEL_CASE_IDS, MODE)

  it('retires every case: its golden stays committed for the Rust replay', () => {
    expect(retired.size).toBe(RESUME_CANCEL_CASE_IDS.length)
    expect(retired.size).toBeGreaterThanOrEqual(RESUME_CANCEL_FLOOR)
  })

  it('keeps the manifest, the floor and the folder in step with the case list', () => {
    syncManifest(
      'resume_cancel',
      RESUME_CANCEL_CASE_IDS,
      RESUME_CANCEL_FLOOR,
      MODE
    )
    assertManifest(
      'resume_cancel',
      RESUME_CANCEL_CASE_IDS,
      RESUME_CANCEL_FLOOR,
      MODE
    )
  })

  it('fails the floor guard on an empty case list', () => {
    expectEmptyCasesToFail('resume_cancel', RESUME_CANCEL_FLOOR)
  })
})
