---
phase: 90-steam-services-and-typescript-depot-path
plan: 20
subsystem: steam
tags: [steam, rust, close-out, validation, roadmap, documentation, goldens]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-19 cm/, userTypes and tokenStore deleted by name, the token channels retired, steamServicesPortComplete; every earlier Phase 90 plan
provides:
  - src-tauri/crates/README.md section 14, the Phase 90 worked example (decisions P-01..P-13, P-02's sign-off status, the shim layer and its schedule, the retired channels)
  - the gamelib-steamsvc crate doc's 90.2 gate-item to golden table (items 1, 2, 3, 5, 6, by family, tag and case id)
  - the ROADMAP Phase 90 SC1 and SC3 wording as it holds, and 90-20 ticked
  - 90-VALIDATION.md Wave 0 ticked, the per-family verification map and the sign-off boxes that hold
  - the full local gate run with every failure classified (fixed, load-sensitive, pre-existing, or environmental)
affects: [90.1, 90.2, 94, 95, 96, 97, 98]

status: complete
commits: 3
plan_head_before: 80986da13c93038364661a99af4ac4eb7da01f70
plan_head_after: cd74043ddbccb9e1512c623d9e574a3b33af3a0b
actuals:
  tokens: 14000
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "A golden family's cases carry a gate-item tag, and the crate doc lists the case ids per 90.2 gate item, so a live failure points straight at the case to replay first"

key-files:
  created: []
  modified:
    - src-tauri/crates/README.md
    - src-tauri/crates/gamelib-steamsvc/src/lib.rs
    - src-tauri/crates/gamelib-steamsvc/src/signin.rs
    - src/backend/__tests__/steamLibPortComplete.test.ts
    - .planning/ROADMAP.md
    - .planning/phases/90-steam-services-and-typescript-depot-path/90-VALIDATION.md

key-decisions:
  - "P-02's sign-off status is recorded as user-approved 2026-12-02 (90-CONTEXT D-24 and the ROADMAP Plans line), so the SC1 wording is the plan's own, not a variant"
  - "The D-30 census in steamLibPortComplete now pins each poll control's deletedBy at the phase of its last TS caller (startInstallPolling 90.2, startUninstallPolling 90.1, readRunningAppId 90.2, invokeSteamPoll 95), as 90-03's D-07 re-schedule set them; the old assertion (deletedBy 90) was the only thing left red by Phase 90's own decision, and the deferred-items note named the close-out as its owner"
  - "No goldens were re-tagged: every case already carries its gate-item tag (refresh-during-install, update-badge, crash-boot-reconcile, sign-in, redeem-errors, mac-steam-managed, none); the work was the table that names the case ids"
  - "STATE.md was not advanced here: the file now describes Phase 94 (Plan 10 of 32, executing) with uncommitted edits from another actor, so advance-plan, record-session and a STATE commit would have corrupted that position; the orchestrator owns the Phase 90 close-out position. STM-02 is not marked complete: this is part 1 of 3 (90.1 and 90.2 remain)"

patterns-established:
  - "Re-schedule census pins to the phase of the last TS caller, not the phase that created the row"

requirements-completed: []

coverage:
  - id: D1
    description: "SC4 / D-03 / D-21: Phase 90 closes on goldens and the full local gate, with no signed build, no live gate and no 90-HUMAN-UAT.md; games.ts, depot/, depotRust/, depot/sharedRedistLocks.ts, bridgeRouteVerdict.ts and launchDispatch.ts are where 90 found them"
    requirement: "STM-02"
    verification:
      - kind: command
        ref: "pnpm planning-gates, lint, codecheck, check:ipc-contract, find-deadcode, smoke:sidecar (all exit 0); cargo test --bin gamelib-shell (exit 0); cargo clippy -p gamelib-steamsvc -p gamelib-steamcm -p gamelib-store --all-targets -D warnings on the host and on x86_64-pc-windows-gnu (exit 0); the existence and absence checks for the 90.1/90.2 scope and 90-HUMAN-UAT.md"
        status: pass
      - kind: command
        ref: "pnpm test:ci (26,305 passed; 12 failures in 6 suites, all classified under Verification) and cargo test over the rust-test.yml crate list (all pass except the classified gamelib-humble and load-sensitive gamelib-depot cases)"
        status: partial
    human_judgment: false
  - id: D2
    description: "D-03 / D-12: a table in the gamelib-steamsvc crate doc maps 90.2 gate items 1, 2, 3, 5 and 6 to golden families and named case ids; cargo doc -D warnings and fmt pass"
    requirement: "STM-02"
    verification:
      - kind: command
        ref: "RUSTDOCFLAGS='-D warnings' cargo doc -p gamelib-steamsvc --no-deps; cargo fmt -p gamelib-steamsvc --check; every case id in the table was checked against the fixture files and their tags by script"
        status: pass
    human_judgment: false
  - id: D3
    description: "P-01..P-13 are recorded where later phases read them: README section 14 (all thirteen in a table, P-02 with its sign-off) and the crate doc"
    requirement: "STM-02"
    verification:
      - kind: command
        ref: "npx prettier --check src-tauri/crates/README.md; grep -q '^## 14\\. ' src-tauri/crates/README.md; a loop confirming a '| P-NN ' row for each of the thirteen"
        status: pass
    human_judgment: false
  - id: D4
    description: "SC1 and SC3 wording in the ROADMAP Phase 90 entry states what holds, once each, and only the Phase 90 entry changed"
    requirement: "STM-02"
    verification:
      - kind: command
        ref: "the plan's awk/grep counts (1 and 1) scoped to the Phase 90 entry; git diff -U0 .planning/ROADMAP.md touched only lines 1266, 1268 and 1314; pnpm planning-gates 12/12"
        status: pass
    human_judgment: false
---

# Phase 90 Plan 20: Close-out Summary

**Phase 90 is closed in code and in its records: the full local gate ran, the decisions P-01..P-13 and the shim schedule are in README section 14, the crate doc maps the 90.2 gate items to the goldens by case id, and the ROADMAP says what the phase delivered.**

## Performance

- **Duration:** about 7 h 24 min wall clock, almost all of it waiting on `pnpm test:ci` and the 30-crate `cargo test` run on a machine shared with a graph sync and other work (hands-on time was under an hour)
- **Started:** 2026-12-02T10:57:49Z
- **Completed:** 2026-12-02T18:22Z
- **Tasks:** 3
- **Files:** 6 changed across three commits (about 285 insertions, 28 deletions)

## Accomplishments

- **Tracer gate (Task 1).** Every pnpm script in the verify block passes; `cargo test --bin gamelib-shell` and the clippy runs on the host and `x86_64-pc-windows-gnu` pass. Phase 90's 90.1/90.2 scope is intact (`games.ts`, `depot/`, `depotRust/`, `depot/sharedRedistLocks.ts`, `bridgeRouteVerdict.ts`, `launchDispatch.ts` exist; no `90-HUMAN-UAT.md`). `90-VALIDATION.md` has Wave 0 ticked, a per-family map (family, case count, port plan, Rust replay, gate item, command) and the sign-off boxes that hold; `nyquist_compliant` is untouched and `wave_0_complete` is now true.
- **README section 14 (Task 2)** in the shape of sections 12 and 13: what moved, ports, async entry points (P-06), the token cache, the configure gate, the sign-in frame (P-10), Refresh as one op (P-02, P-04, P-05), the shim layer and its schedule (P-01), timeouts (P-08), the retired channels (P-11), the goldens, the deletion gate, a P-01..P-13 table with P-02's sign-off, and lessons.
- **Crate-doc gate map (Task 2).** Items 1, 2, 3, 5 and 6 point at families, tags and case ids (item 1: `refresh--install-in-flight`, the `client_setup` and `trigger` groups; item 2: the three `update-badge` cases; item 3: the seven `probe`, four `session` and one deferred `refresh` crash-boot-reconcile cases; item 5: token, trigger, signin_qr, signin_credentials, signout and session; item 6: the 23 `redeem-errors` cases). Item 4 is stated as 90.2's own code.
- **ROADMAP wording (Task 3).** SC1 and SC3 now read as the plan specifies; 90-20 is ticked; the 90.1 and 90.2 entries are untouched.

## Task Commits

1. **Task 1 (tracer):** `6aaede64c` test(90-20): D-30 poll-control census follows the D-07 re-schedule; 90-VALIDATION map and sign-off
2. **Task 2:** `c510a796e` docs(90-20): README section 14 and the crate doc's 90.2 gate-item map
3. **Task 3:** `cd74043dd` docs(90-20): ROADMAP Phase 90 SC1 and SC3 wording and the plan list

The tracer gate ran with `human_verify_mode` at its default and an automated-only `<verify>`: the full gate was run end to end on the proven slice and its failures classified (below) before Tasks 2 and 3 were committed.

## Decisions Made

See `key-decisions`. For 90.1 and 90.2's planners: README section 14 is the one place the P-decisions and the shim schedule are collected, and the crate doc's table is the first stop when a 90.2 gate item fails.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] steamLibPortComplete D-30 asserted `deletedBy: 90` for the four poll controls**
- **Found during:** Task 1 (`pnpm test:ci`; first logged by 90-14 in `deferred-items.md`, which names the close-out as owner)
- **Issue:** 90-03's D-07 re-schedule moved those rows to the phase of their last TS caller (90.2, 90.1, 90.2, 95); the census still pinned 90.
- **Fix:** The test's table carries each row's name and expected phase and its title and doc comment say why. The suite passes (62 tests).
- **Files modified:** `src/backend/__tests__/steamLibPortComplete.test.ts`
- **Commit:** `6aaede64c`

**2. [Rule 3 - Blocking] `cargo doc -p gamelib-steamsvc -D warnings` failed on two links to private items**
- **Found during:** Task 2 (the plan's verify command)
- **Issue:** `signin.rs` module docs linked `spawn_detached` and `DoneInfo`, both private (`rustdoc::private_intra_doc_links`).
- **Fix:** Both became plain code spans; no code changed.
- **Files modified:** `src-tauri/crates/gamelib-steamsvc/src/signin.rs`
- **Commit:** `c510a796e`

**3. [Rule 1 - Plan inconsistency] Case counts and the trigger group in my first drafts**
- I first wrote refresh as 57 cases, session as 27 and a `trigger--origin-login-success` entry under the sign-in tag. The MANIFEST counts are refresh 42 and session 28, and `trigger--origin-login-success` is tagged `refresh-during-install`. Both documents were corrected before commit and every case id in the crate doc was checked against the fixtures and their tags by script.

### Not done, by design

- **No live run.** The plan has no human-verify checkpoint and D-03 forbids a Phase 90 live gate. The first live Refresh, sign-in, redeem and guided install through the shims (and the no-new-Keychain-prompt measurement owed since 90-14 and 90-07) belong to 90.2's gate. Nothing here claims they were exercised.
- **STATE.md was not advanced and STM-02 was not marked complete** (see `key-decisions`). `roadmap update-plan-progress` is run after this file exists.

## Known Stubs

None. This plan wrote documentation and one test table.

## Threat Flags

None new. T-90-61 (a 90 defect surfacing in 90.2 with no trail) is mitigated by the gate-item map in the crate doc; T-90-62 (ROADMAP clobbering) by scoped edits, checked by `git diff -U0` touching only the Phase 90 entry; T-90-SC: no package was installed.

## Verification

Passing: `pnpm planning-gates` (12/12), `pnpm lint` (0 errors), `pnpm codecheck`, `pnpm check:ipc-contract`, `pnpm find-deadcode`, `pnpm smoke:sidecar`, `cargo test --bin gamelib-shell`, `cargo clippy -p gamelib-steamsvc -p gamelib-steamcm -p gamelib-store --all-targets -- -D warnings` on the host and on `x86_64-pc-windows-gnu`, `cargo doc -p gamelib-steamsvc -D warnings`, `cargo fmt -p gamelib-steamsvc --check`, `npx prettier --check` over the changed `.ts` and README paths. `.planning` files are prettier-ignored.

Not clean, each classified:

| Failure | Class | Owner |
| ------- | ----- | ----- |
| `pnpm test:ci`: `humbleFixtureRedaction.test.ts`, `humble/__tests__/oracle/realCapture.oracle.test.ts` (3 tests) | pre-existing: the untracked `src-tauri/crates/gamelib-humble/tests/fixtures/recorded/real/` capture | Phase 94 (Humble) |
| `valveClient.test.ts` "rejects a symlink entry"; `iconGeometry.oracle.test.ts` (darwin `sips`, 5 tests); `meta/__tests__/rustTestWorkflow.test.ts` "rejects a workflow whose step is conditional" | pre-existing, none touch Phase 90 files | as logged in `deferred-items.md` |
| `meta/__tests__/updaterSigningKey.test.ts` (2 tests, 120 s timeouts) | load-sensitive: passes alone (8/8, 70 s) | none |
| `cargo test -p gamelib-depot --test fetch`: two host-demotion timing cases | load-sensitive: passes alone (21/21) | none |
| `cargo test -p gamelib-humble --test golden_app_id_resolver`: `the_real_capture_check_runs_once_it_is_recorded` | pre-existing: the same untracked `recorded/real/` capture | Phase 94 (Humble) |
| `cargo clippy ... --target x86_64-unknown-linux-gnu` | environmental: this Mac has no `x86_64-linux-gnu-gcc` or Linux sysroot, so `ring` and `aws-lc-sys` fail in their build scripts before clippy reaches any GameLib code (a clang attempt failed on missing `assert.h`). Not run here; the same three crates pass clippy on the host and Windows targets, and the Linux leg is the CI one | CI |

Also still as logged and untouched: `cargo clippy --bin gamelib-shell -D warnings` (12 errors in untouched files) and `cargo fmt --check` on the generated `src/ipc_contract.rs`. The plan's verify command does not include them.

## Issues Encountered

The machine was heavily loaded throughout (a gsd-graph sync, `pnpm lint` and jest competing with cargo), which produced the two load-sensitive failures above and long waits. `git status` showed `.planning/STATE.md` and `89-VERIFICATION.md` modified by another actor mid-run; I did not stage or touch either.

## Self-Check: PASSED

- FOUND: `src-tauri/crates/README.md` (section 14), `src-tauri/crates/gamelib-steamsvc/src/lib.rs`, `90-VALIDATION.md`
- FOUND commits: `6aaede64c`, `c510a796e`, `cd74043dd`
- ABSENT (as required): `90-HUMAN-UAT.md`
