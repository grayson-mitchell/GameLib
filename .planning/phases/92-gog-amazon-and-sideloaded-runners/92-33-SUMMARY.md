---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 33
subsystem: rust-port
tags: [rust, gog, setup, redist, review-fix, wr-05, wr-01, d-13, gap-closure]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-31 golden_setup rig (host_form comparisons); library::reads::is_plain_app_name"
provides:
  - "gog_setup answers gog_setup:bad-args for a non-plain app name before any path is built or read (WR-05)"
  - "RedistStatus::Abort; the gog-redist update answers abort for an aborted gogdl redist run (WR-01)"
  - "golden/install/deltas.json key gog-redist-update-abort-answers-abort"
affects: [92.1]

actuals:
  tokens: 2500   # chars/4 over the added lines of the net diff in src-tauri (9.9k chars)
  tasks: 2
  # MEASURED: git rev-list --count d8bbdf63db..HEAD is 2, both 92-33 commits. The docs commit follows.
  commits: 2
plan_head_before: d8bbdf63db2db50f7738212728af78d443e6c954
plan_head_after: dc944bd94665f4ed9144d08e36cf9e0d89c236fb

tech-stack:
  added: []
  patterns:
    - "An op that turns an app name into a path refuses a non-plain name with <op>:bad-args before any join"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/tests/setup_args.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/setup.rs
    - src-tauri/crates/gamelib-gog/src/redist.rs
    - src-tauri/crates/gamelib-gog/src/game/update.rs
    - src-tauri/crates/gamelib-gog/tests/golden_setup.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json

key-decisions:
  - "The abort arm in update_redist is read before the error arm (as the game update's is), so a run that is both aborted and carries an error text is Abort and writes no 'Failed to update redist' line"
  - "The status mapping is a small private fn redist_status in update.rs so a unit test can hold it without a run"

requirements-completed: [STO-02]
---

# Phase 92 Plan 33: gog_setup app-name check and the aborted redist update Summary

`gog_setup` now refuses an app name that is not plain before it builds a manifest or support path, and an aborted `gogdl redist` run is answered `abort` instead of `done`.

## Commits

- `b3badc697f` fix(92-33): gog_setup refuses an app name that is not plain before any path is built (WR-05, Task 1, tracer)
- `dc944bd946` fix(92-33): an aborted redist update answers abort, not done (WR-01, Task 2)

## WR-05 (Task 1)

The `gog_setup` route arm calls `crate::library::reads::is_plain_app_name` right after the decode and before `GamelibSetupSteps::new`; a name that fails answers `gog_setup:bad-args`. The new `tests/setup_args.rs` goes through the crate's `dispatch` over the harness `Rig`: `..\..\x`, `../x`, `a/b`, `/abs`, `C:\x`, empty, `-x`, `.`, `..`, `a b` and a NUL name each answer `bad-args`, the profile tree is byte-identical before and after, no spawns file appears and no `Setup:` log line is written. Three plain names (`1207658930`, `gog-redist`, `some_game-2`) are not `bad-args`. Before the fix the first test failed (RED).

## WR-01 (Task 2)

`RedistStatus::Abort` (`as_str` is `abort`); `update_redist` matches `result.abort == Some(true)` first. `update_redist_entry` maps through the new `redist_status` (Done to done, Error to error, Abort to `Status::abort()`). The crate had no other `RedistStatus` match. New tests: `setup_update_redist_answers_abort_for_an_aborted_run` (five runner outcomes, including abort with an error text, and the `Failed to update redist` log line only on `Error`), `golden_setup_deltas_json_names_the_redist_abort_delta` and the mapping unit test in `game::update`.

## New delta key

`gog-redist-update-abort-answers-abort` in `golden/install/deltas.json` (appended; every other key kept, checked against `b0f6d4c663`): the TS answered `done` for every run that did not fail, so the download manager marked a half-downloaded redist entry finished; Rust answers `abort` as `gog-update-abort-answers-abort` did for game updates. No recorded redist case ends aborted, so every recorded case replays at its floor (setup-/redist- 18, install 25, lifecycle 32).

## Deviations from Plan

### Verify gate scoped (not a code deviation)

The plan's `cargo clippy -p gamelib-gog --all-targets ... -D warnings` is red at HEAD on `import.rs:47` (`clippy::enum_variant_names`, already in `deferred-items.md`) and it stops the lib compile. I ran clippy over `--lib` plus the touched test targets (`setup_args`, `golden_setup`, `golden_install`) with `-A clippy::enum_variant_names`: clean. `cargo fmt --check -p gamelib-gog` is clean. The CLI tests (`gamelib-gog-cli`) passed in Task 1. The `golden_setup` stub runner gained an `abort` field (two constructors updated), which the plan listed under files only in outline.

Otherwise none: the plan was executed as written.

## Known Stubs

None.

## Threat Flags

None. T-92-162 and T-92-163 are closed by the Task 1 check; T-92-164 by Task 2.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-gog/tests/setup_args.rs
- FOUND commits b3badc697f and dc944bd946 (ancestors of HEAD)
