---
phase: quick-261205-0ya
plan: 01
subsystem: launch
tags: [rust, gamelib-launch, prepare_wine, golden, wine]
status: complete
requires: []
provides:
  - "prepare_wine_begin stops on an invalid game wine with the both-invalid answer"
  - "golden/prepare_wine delta game-wine-invalid-stops-early, derived in the replay from the unchanged recordings"
affects:
  - src-tauri/crates/gamelib-launch (prepare_wine begin step and its golden replay)
tech-stack:
  added: []
  patterns:
    - "Replay derives a changed outcome from frozen recordings (trace signature + derived begin/result/tree), checked on Windows by a recordings-only test"
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json
    - .planning/todos/completed/2026-11-25-prepare-wine-launch-goes-on-with-an-invalid-game-wine-when-the-default-is-valid.md (moved from pending/)
decisions:
  - "Fail early (user decision, 2026-12-05): an invalid game wine stops prepare_wine's begin step with the both-invalid answer; the default wine is never used, because the funnel's check_wine already offers it interactively (finding 3)"
  - "The default wine's validity is still asked, so the 23 derived traces have the shape of the 25 both-invalid recordings"
metrics:
  duration: "~45 min"
  completed: 2026-12-05
estimate:
  tokens: 80000
  tasks: 2
actuals:
  tokens: 10900
  tasks: 2
  commits: 2
plan_head_before: 604fe1bc5e4a38c4ea68a4e3754b5e5620deb815
plan_head_after: 778a741164f6f2c20df65faab27cba98af363ebf
---

# Quick 261205-0ya: an invalid game wine stops prepare_wine's begin step Summary

`prepare_wine_begin` now gives the both-invalid `{ success: false }` (no reason, no log line, nothing written, no bottle check) whenever the game's wine is invalid. It still asks whether the default wine is valid, as the TS did, and never uses it. The golden replay derives the 23 affected recordings, which are left unchanged, and the new `game-wine-invalid-stops-early` delta records the change.

## Commits

| Task | Commit | Subject |
|------|--------|---------|
| 1 | `6edbcc9a4` | fix(quick-261205-0ya): an invalid game wine stops prepare_wine's begin step, op and golden together |
| 2 | `778a74116` | docs(quick-261205-0ya): close the invalid-game-wine prepare_wine todo |

Task 1 holds exactly the three planned paths. Task 2 holds only the rename and the Resolution: the pending path shows as removed and the completed path as added. That removal is the only deletion, and it was intended.

## RED run (before the op change)

- `--lib prepare::wine_begin::` with the HEAD op had 2 passed and 2 failed, as planned:
  - Test A `an_invalid_game_wine_stops_the_step_when_the_default_is_valid` failed. HEAD answered `success: true, prefix_updated: true` with a `Winetricks packages` log line.
  - Test D `a_crossover_game_wine_that_is_invalid_stops_before_the_bottle_check` failed. HEAD answered `failure_reason: Some("CrossOver bottle \"Bottle1\" does not exist")`.
  - Tests B and C passed.
- `--test golden_launch` with the helper stubs had 4 passed and 3 failed:
  - `the_game_wine_invalid_cases_derive_the_both_invalid_outcome` and `the_prepare_wine_deltas_file_records_the_game_wine_guard` failed, as planned.
  - The existing `the_prepare_wine_deltas_file_records_the_galaxy_dummy_skip` failed too, because its key assertion had already been moved to the two-key set and `deltas.json` still held one key. That was expected.

## Verification (Windows host, after)

| Check | Baseline @604fe1bc5 | Result |
|-------|---------------------|--------|
| `cargo test -p gamelib-launch --lib prepare::` | 37 passed | **41 passed**, 0 failed |
| `--lib prepare::wine_begin::` | 0 | **4 passed** |
| `--test golden_launch` | 5 passed | **7 passed** (the cfg(unix) replay compiles out) |
| `cargo +1.99.1 clippy -p gamelib-launch --all-targets -- -D warnings` | exit 0 | exit 0 |
| `cargo fmt -p gamelib-launch --check` | exit 0 | exit 0 |
| `deltas.json` layout and content check | error | prints `2` |
| No recording edited or added (fixtures git-diff gate) | 0 | 0 |
| No TS launch file touched | 0 | 0 |
| `const DELTAS: [&str; 11]` | 0 | 1 |
| `FINISH_HALVES_FLOOR: usize = 339` | 0 | 1 |
| Helper call sites on code lines | 0 | 11 |
| Paths prettier would check | 0 | 0 (both `.rs` files have no parser and the fixture is ignored; `cargo fmt` is the formatter check) |
| `pnpm -s planning-gates` | 12/12 | 12/12 |

The Windows test `the_game_wine_invalid_cases_derive_the_both_invalid_outcome` confirms these against the recordings:
- The trace signature selects the same 23 cases as the input rule, and none of them has `engineSettings`.
- The derived begin half has the shape of `named-both-wines-invalid/begin.json`.
- The seed-tree rule equals the recorded `tree.json` of all 25 both-invalid cases.
- With the derivation, 339 cases have a finish half and 52 end in the begin half.
- 4 of the Galaxy-pair cases are derived and 19 are replayed.

**The cfg(unix) `golden/prepare_wine` replay (`every_golden_prepare_wine_case_replays_both_halves`) was NOT run locally.** This host has no Linux target and no WSL. Nothing was pushed, and no branch or workflow was created. It will first run on the `ubuntu-latest` and `macos-latest` legs of `.github/workflows/rust-test.yml` on the next push to `main`, and the darwin clippy ratchet will lint it there.

To lower that risk, I compiled the unix-only glue on Windows once:
- I made a temporary copy of `golden_launch.rs` as `tests/zz_scratch_unix_glue.rs`. In it the module's `#[cfg(unix)]` was removed and `std::os::unix::fs::PermissionsExt` was swapped for a local shim trait.
- `cargo +1.99.1 clippy --test zz_scratch_unix_glue -- -D warnings` exited 0.
- I then deleted the scratch file, and it was never staged.

This shows the glue type-checks and is clippy-clean. It does not show the replay passes.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug in plan] Test B as written could not be green at HEAD**
- **Found during:** Task 1, RED run.
- **Issue:** The plan calls Test B a "guard, green at HEAD", but also says to prove B by building A's reply and B's reply and comparing them. At HEAD, A's run carries on and answers success, so that comparison fails at HEAD.
- **Fix:** B now checks the both-invalid run against the shared `stopped()` reply and the `STOPPED_CALLS` constant, and asserts no spawn and no prefix folder. Tests A and D check against the same `stopped()` and `STOPPED_CALLS`, so after the fix all three answers are the same one by transitivity. B passes at HEAD and still guards the both-invalid path.
- **Files modified:** `src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs`
- **Commit:** `6edbcc9a4`

**2. Commit trailer:** The plan's context says `Co-Authored-By: Claude Opus 5.5`. The orchestrator's constraints and the session attribution say `Claude Sonnet 5.5`, so both commits carry the Sonnet 5.5 trailer.

### Notes (not deviations)
- I did not run the plan's guard mutations separately:
  - The "restore the HEAD branch" mutation is the RED run above, which made A and D fail.
  - Dropping `mac-crossover-010` from `GAME_WINE_INVALID_CASES` would not compile, because the array is typed `[&str; 23]`. A substitution of the same length would fail the `derived == GAME_WINE_INVALID_CASES` assertion.
- Test C needs no seeded prefix to avoid a spawn: the in-process prefix check finds no wine binary on disk and returns early. The prefix is seeded anyway, as the plan asks.
- `graphify update .` exited 0. Nothing under `graphify-out/` was staged.
- The unrelated tree changes (`boot_bounds.rs`, `steamLoginPollLifecycle.test.tsx`, and the untracked `.planning/` dirs) were left untouched and uncommitted.

## Threat model

- T-0ya-01 is mitigated. Test A asserts the stop has no failure reason and an empty log, so no wine path or bottle name reaches the reply.
- T-0ya-02 is mitigated. The fixtures git-diff gate shows no recording changed, and the derived tree rule is checked against all 25 both-invalid recordings.
- T-0ya-03 is transferred. This SUMMARY and the todo's Resolution both say the Unix replay was not run locally.
- No new security surface was added.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs
- FOUND: src-tauri/crates/gamelib-launch/tests/golden_launch.rs
- FOUND: src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json
- FOUND: .planning/todos/completed/2026-11-25-prepare-wine-launch-goes-on-with-an-invalid-game-wine-when-the-default-is-valid.md
- FOUND: commit 6edbcc9a4
- FOUND: commit 778a74116
