---
phase: 94-humble-bundle-and-shortcuts
plan: 36
subsystem: release
tags: [humble, uat, gap-closure, signed-build, d-10, ci]
requires:
  - phase: 94-33
    provides: "sign-in probe measures the action path; session-expired sync/reveal flag expired; redirect line names the landed host"
  - phase: 94-34
    provides: "run.sh single-quoted executable (WR-05); no Icon= line for a control-character path (WR-04)"
  - phase: 94-35
    provides: "Keys screen expired-session warning with Reconnect"
provides:
  - "94-HUMAN-UAT.md item 6 (pending), R1 to R8 re-run order, amended literals, deliberate changes, test-1 Gaps entry"
  - "main pushed; CI proof for main @ 3d00a1603"
  - "signed, notarised draft GameLib v0.15.3 (release/v0.15.3 @ 69fa1db29) whose identity equals the v0.13.0 base"
affects: [94-37]
tech-stack:
  added: []
  patterns: ["version bump commit built with git plumbing on the pushed main head, never on local main"]
key-files:
  created: []
  modified:
    - .planning/phases/94-humble-bundle-and-shortcuts/94-HUMAN-UAT.md
    - .planning/phases/94-humble-bundle-and-shortcuts/94-VALIDATION.md
key-decisions:
  - "Operator chose push-main-and-build: main pushed, rust-test.yml watched, release/v0.15.3 bumped and built as a draft"
  - "Bump parent is the pushed main head 3d00a1603, not the local head (another session had committed 96b05121b locally)"
  - "Carried CI failures outside files 94-33 to 94-35 touched are recorded, not fixed (plan rule)"
requirements-completed: [SVC-04, SVC-05]
status: complete
commits: 11
plan_head_before: 4c2e865bfec0c5e1e0dbf40f4ae127e67290be50
plan_head_after: 4299de4629f712a1c31426fb88667b319646bd31
actuals:
  tokens: 4000
  tasks: 3
  commits: 11
completed: 2026-12-07
---

# Phase 94 Plan 36: Item 6 and the signed re-run build Summary

**94-HUMAN-UAT.md carries the CR-01 re-run (item 6, pending, run only by 94-37), and the gap-closure code is on origin/main and built as the signed, notarised draft v0.15.3 whose designated requirement, TeamIdentifier and Authority chain equal v0.13.0's.**

## Accomplishments
- Task 1 (`835007945`): item 6 with `expected:` inline, the R1 to R8 re-run order with the jar-premise checks, the amended redirect literal row plus five new literal rows tied to their emitters, three deliberate-change bullets, the test-1 Gaps entry.
- Task 2: the operator's choice (`push-main-and-build`, jest suites fixed first, `persist_window.rs` exempted from the dirty guard) recorded verbatim in 94-VALIDATION.md before any push (`3d00a1603`).
- Task 3: `main` pushed `a5a7b52f8..3d00a1603`; `release/v0.15.3` pushed (bump `69fa1db29`, five files, 8/8 lines); `release-tauri.yml` run `47804695951` (`dry_run=false`) green on all three legs; draft `GameLib v0.15.3` (isDraft true, not published). Identity recorded beside v0.13.0 (`4299de462`).

## Task Commits
1. Item 6 and literals: `835007945` (docs)
2. Choice recorded: `3d00a1603` (docs)
3. CI proof, build identity, UAT bullet: `4299de462` (docs)
4. Bump (remote-only branch, not on main): `69fa1db29` on `release/v0.15.3`

`commits: 11` is the measured `rev-list` count from the ledger base; 8 of those are other sessions' commits on the shared main (90.2, 90.4, quick-prepush fixes). This plan's own are items 1 to 3 above plus the SUMMARY commit.

## CI proof (main @ 3d00a1603)
- Rust test run `47800056377`: each leg failed on exactly one carried test, none in a file 94-33 to 94-35 touched. macOS and Linux: `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`; Windows: `direct::tests::launcher_settings_declare_the_paradox_launcher`. `golden_app_id_resolver::the_real_capture_check_runs_once_it_is_recorded` now passes on all three.
- D-11 golden replays (`golden_text`, `golden_add`, run.sh quoting, control-character icon test) `ok` on macOS, Linux and Windows.
- Test `47800056376`, Code check `47800056341`, Lint `47800056271`: success. Supply-chain audit `47800056600`: failure, new advisories RUSTSEC-2026-0649 and 0650 on `serde_json` (needs `cargo update -p serde_json`), recorded and not fixed here.

## Re-run build identity
Identifier, TeamIdentifier `S7U223QWXJ`, Authority chain, designated-requirement sha256 `68d712d0...8b91`, spctl (Notarized Developer ID) and stapler all equal v0.13.0's; `codesign --verify --deep --strict` passes; CFBundleShortVersionString `0.15.3`; CDHash `c23abdf2ef471da4e497df899db8e77ed49498fe`. `Re-run head: 69fa1db29b94848fdcecf45a2961d23fb8bca428`. `Re-run gate: pending (owed by 94-37)`.

## Deviations from Plan

**1. [Rule 1 - Bug in plan check] Task 1's node check expected 6 items**
- `parseUatItemsWithStats` returns only outstanding items plus the Gaps entry: `headingsSeen 0`, 3 items (item 1 issue, item 6 pending, Gaps), over six column-0 `### N.` headings. 94-37 should expect these numbers.

**2. [Rule 1 - Bug] First 94-VALIDATION.md insert landed mid-line**
- **Found during:** Task 3 verify
- **Issue:** the choice block (committed and pushed in `3d00a1603`) was inserted at the first occurrence of `## Live gate (94-32)`, which sits inside the `Gate:` line, not at the heading.
- **Fix:** moved the whole `### Re-run build (94-36)` block under `## Signed builds (D-10)`, restored the `Gate:` line (`4299de462`). The pushed `3d00a1603` therefore holds the misplaced block until this commit is pushed; no content differs.

**3. [Operational] First `git push origin main` failed after the pre-push hook passed**
- Another session moved `origin/main` meanwhile (`a5a7b52f8`). A hook dry run and a second push succeeded; no force.

**4. [Operational] Bump parent**
- The bump was built on pushed `3d00a1603`, not local `main` (`96b05121b`, another session's unpushed docs commit), so the release branch publishes only what CI ran.

**5. [Outside plan, not fixed] Supply-chain audit failure** on `serde_json` advisories (above); all other failures are the carried set. No follow-up fix commit was needed or made.

## Known Stubs
None.

## Threat Flags
None. No dependency changed; the bump changes version strings only. The amended contract records counts, hashes and status words only.

## Self-Check: PASSED
- 94-HUMAN-UAT.md item 6, 94-VALIDATION.md `### Re-run build (94-36)`, one `Re-run gate:` line, one `Re-run head:` line: found.
- Commits `835007945`, `3d00a1603`, `4299de462` are ancestors of HEAD; `69fa1db29` is on `origin/release/v0.15.3`; `gh release view v0.15.3` isDraft true; `pnpm planning-gates` no FAIL; `git diff --quiet HEAD -- package.json src-tauri/tauri.conf.json` exit 0 (bump never on main).
