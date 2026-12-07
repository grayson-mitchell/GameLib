---
phase: 89-steam-library-state
plan: 02
subsystem: testing
tags: [steampoll, acf, review-closure, todos, phase-80]
status: complete

requires:
  - phase: 80-steam-install-uninstall-and-update-polling-state-machines
    provides: the A-WR-01 and A-WR-02 fixes (c4a444479, 4a4100057) and the 80-REVIEW findings this plan closes and files
provides:
  - "six A-WR-01 case tests in acf_copies_security.rs (dot segment, case-differing, unix trailing dot/space, NUL, ADS)"
  - "80-REVIEW.md closure section naming the commits, the tests and this plan"
  - "six triaged todos for A-IN-01, A-IN-02, A-IN-04, A-IN-05, IN-03 and IN-04"
affects: [89-04, 89-05, 89-06, 89-07, 89-14, 89-15, 89-16, 89-17, 89-18, 89-19]

actuals:
  tokens: 2967
  tasks: 2
  commits: 2
plan_head_before: e941f42f45543346c5ca58acdd917332c5f1545e
plan_head_after: fd1b86b635848afbd7a3c4c91211d3726a2c08b5

tech-stack:
  added: []
  patterns:
    - "A-WR-01 spellings share one helper pair: assert_other_spelling_keeps_shared_dir and its unix mirror assert_other_spelling_is_a_different_folder"

key-files:
  created:
    - .planning/todos/pending/2026-11-28-steampoll-remove-file-result-ignored.md
    - .planning/todos/pending/2026-11-28-steampoll-dead-canon-root-parent-check.md
    - .planning/todos/pending/2026-11-28-steampoll-pending-outcome-take-before-retarget-guard.md
    - .planning/todos/pending/2026-11-28-steampoll-cli-enables-testing-feature.md
    - .planning/todos/pending/2026-11-28-cancelled-running-poll-emits-after-stop.md
    - .planning/todos/pending/2026-11-28-steampoll-installdir-case-fold-ignores-unicode-normalization.md
  modified:
    - src-tauri/crates/gamelib-steampoll/tests/acf_copies_security.rs
    - .planning/milestones/v0.10-phases/80-steam-install-uninstall-and-update-polling-state-machines-in/80-REVIEW.md
    - .planning/phases/89-steam-library-state/89-CONTEXT.md
    - .planning/ROADMAP.md

key-decisions:
  - "A-WR-01 and A-WR-02 are closed with no production change: every missing case passed against the existing acf_copies.rs"
  - "The Phase 89 ROADMAP research flag reads Done (89-RESEARCH.md) with the two closures and the outbox-retired poison cap named"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "Every A-WR-01 spelling the review listed has a named test: dot segment, case-differing (macOS/Windows conflict, Linux distinct), trailing dot/space distinct on unix, NUL and ADS as conflicts"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steampoll/tests/acf_copies_security.rs"
        status: pass
    human_judgment: false
  - id: D2
    description: "A-WR-02 is pinned by the existing start_racing_stop_on_other_threads_never_orphans_a_poller (28 passed in tests/running.rs); CONTEXT D-07's test reference corrected"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steampoll/tests/running.rs#start_racing_stop_on_other_threads_never_orphans_a_poller"
        status: pass
    human_judgment: false
  - id: D3
    description: "Six surviving Phase 80 findings filed as todos with severity, platform, ready in order; closure recorded in 80-REVIEW.md and the ROADMAP research flag"
    requirement: STM-01
    verification:
      - kind: other
        ref: "pnpm planning-gates: 12/12 passed; six todos carry ready: code"
        status: pass
    human_judgment: false
---

# Phase 89 Plan 02: Phase 80 Warning Closure Summary

**The two Phase 80 warnings (A-WR-01 shared-folder conflict scan, A-WR-02 running-poll start/stop race) are closed with six new named tests and no production change, and the six surviving review findings are filed as triaged todos.**

## Performance

- **Duration:** about 20 min (start time was not captured at the start of the run)
- **Completed:** 2026-11-28
- **Tasks:** 2 (a tracer and an auto task)
- **Files:** 1 Rust test file modified, 6 todos created, 3 planning files modified

## Accomplishments

- `acf_copies_security.rs` gained `keeps_shared_dir_when_other_installdir_has_dot_segment` (the tracer, `Studio/./GameB`), `case_differing_other_spelling_is_a_conflict` (macOS and Windows), `case_differing_other_spelling_is_distinct_on_linux`, `trailing_dot_or_space_is_distinct_on_unix` (the negation of the Windows case), `nul_in_other_installdir_is_a_conflict` and `alternate_data_stream_form_is_a_conflict`. A unix-only helper, `assert_other_spelling_is_a_different_folder`, mirrors the existing keeps-shared-dir helper. On macOS the file runs 24 tests (19 before); the Linux case is compiled out there.
- All six passed against the existing `top_level_segment` and `same_installdir`, so there are no "D-07 fixes" and `acf_copies.rs` is untouched.
- A-WR-02 is verified by `start_racing_stop_on_other_threads_never_orphans_a_poller` in `tests/running.rs` (28 passed); no interleave case is missing. 89-CONTEXT D-07 now names that test instead of the `install_loop.rs` barrier test.
- Six todos: A-IN-01 (`remove_file` result ignored), A-IN-02 (dead `canon_root.parent()` check), A-IN-04 (`pending_outcome.take()` order), A-IN-05 (`testing` feature in the CLI), IN-03 (cancelled running poll emits after `stop()`; stays open, D-10/D-11 do not touch the running poll) and IN-04 (`severity: medium`, `platform: macos`: the case fold ignores Unicode normalization). Each body gives the review's location and the current line, because the lines had drifted.
- `80-REVIEW.md` gained `## Closure (Phase 89, 2026-11-28)`; the ROADMAP Phase 89 research flag now reads Done.

## Task Commits

1. **Task 1 (tracer): every missing A-WR-01 case** - `6ab81452d` (test)
2. **Task 2: todos, 80-REVIEW closure, CONTEXT correction, ROADMAP flag** - `fd1b86b63` (docs)

## D-07 fixes

None. No new case failed.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Task 1's `<verify>` test-count grep targets the wrong file**
- **Found during:** Task 1
- **Issue:** the grep expects at least 29 passed in `--test acf_copies_security`. That file had 19 tests before and holds 24 now on macOS (25 on Linux); the 28 in the plan's baseline is the `tests/running.rs` count. The grep as written cannot pass on any OS.
- **Fix:** ran the same checks with the right numbers: `acf_copies_security` 24 passed (19 plus 5 that run on macOS), `running` 28 passed unchanged, `cargo clippy -p gamelib-steampoll --all-targets -- -D warnings` clean, `cargo fmt -p gamelib-steampoll --check` clean. The six function names are each present once (the acceptance criterion).
- **Files modified:** none.

**2. [Rule 3 - Blocking] The ROADMAP flag wording**
- **Found during:** Task 2
- **Issue:** the first replacement still began "Needs deeper research", against the acceptance criterion.
- **Fix:** the flag now reads `Done (89-RESEARCH.md; ...)`, matching the form Phases 88 to 88.3 use. Amended into the Task 2 commit before any later work.
- **Commit:** `fd1b86b63`

**Total deviations:** 2 (both blocking-class wording or verify-target corrections). **Impact:** none on the result.

## Known Stubs

None.

## Threat Flags

None. The change is tests and planning records; T-89-03 is mitigated by the pinned cases and T-89-SC by installing nothing.

## Verification

- `cargo test -p gamelib-steampoll --test acf_copies_security`: 24 passed. `--test running`: 28 passed.
- `cargo clippy -p gamelib-steampoll --all-targets -- -D warnings` and `cargo fmt -p gamelib-steampoll --check`: clean.
- `pnpm planning-gates`: 12/12 passed. Six `ready: code` todos matched. `Closure (Phase 89` is present in 80-REVIEW.md.
- No prettier check: `.planning` is prettier-ignored and the Rust files have no prettier parser.

## Next

Ready for 89-03.

## Self-Check: PASSED

The test file and all six todo files exist, and both task commits (`6ab81452d`, `fd1b86b63`) are reachable from HEAD. Acceptance criteria re-run: six test names present once each, `running` passes unchanged, six todos with `platform: macos` on the IN-04 one, CONTEXT D-07 names the running.rs test, the ROADMAP flag no longer reads "Needs deeper research".
