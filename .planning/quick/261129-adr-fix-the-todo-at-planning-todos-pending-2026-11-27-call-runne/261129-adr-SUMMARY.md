---
phase: quick-261129-adr
plan: 01
subsystem: launch
tags: [runner, call_runner, chunk-window, golden-replay]
requires: []
provides:
  - "ChunkWindow::trimmed_text: raw chunks joined with nothing and trimmed once by the JS trim set"
  - "named delta result-trimmed-once in golden/runner/deltas.json, with tests/chunk_oracle"
affects: [261129-adt, 261129-adq]
key-files:
  created:
    - src-tauri/crates/gamelib-launch/tests/chunk_oracle/mod.rs
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/stream.rs
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-launch/tests/golden_runner.rs
    - src-tauri/crates/gamelib-launch/tests/runner_real.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
decisions:
  - "The window keeps raw chunks; each stream's result is its window joined with nothing and trimmed once (JS trim set)"
  - "The error handler gets the raw stdout window text then the stderr one (the Legendary rule is line-scoped)"
status: complete
commits: 3
plan_head_before: 4f96de5fda2d3821d4646ec4eb4bcdf165cab501
plan_head_after: ac1d6b31f4f38147a59da95e40ae9c4b77ab809c
actuals:
  tasks: 3
  commits: 3
completed: 2026-11-29
---

# Phase quick-261129-adr Plan 01: call_runner result trims once, not per chunk Summary

A store CLI reply that a pipe cuts mid-token (at a space) now reaches its TS parser whole: the runner window keeps raw chunks and each of stdout and stderr is trimmed once over its joined text.

## Commits

- `f5840b8b2` fix(quick-261129-adr): a token a pipe cuts across two reads keeps its space in the runner result (Task 1)
- `c2b3e0773` test(quick-261129-adr): real-pipe children keep a token's space across two reads and the line break between stdout reads (Task 2)
- `ac1d6b31f` docs(todo): close the call-runner chunk-trim todo (Task 3)

## What changed

- `stream.rs`: `push_trimmed` removed (its only caller is gone); `ChunkWindow::trimmed_text` added; docs updated; unit tests for the split token and for the JS trim set at the two ends only (U+FEFF stripped, U+0085 not).
- `call_runner.rs`: `chunk_callback` pushes raw; `settle` answers `trimmed_text()` for both streams (stderr no longer joined with a newline); the error handler's `joined` text is unchanged code, now over raw chunks (comment added); a `chunk_callback` unit test for the split token on both streams.
- `tests/chunk_oracle/mod.rs`: independent js_trim, a 50-text window, recorded (per-chunk trim) vs new (trim once) forms from a case's own chunks, and a rewrite that refuses an ambiguous match. It calls no workspace crate.
- `golden_runner.rs`: helper results and error-handler texts are rewritten on the WANT side through the oracle; game cases stay under `game-merged-streams` (now using `js_trim`); `result-trimmed-once` added to the delta-name test; `the_trim_once_delta_moves_the_recorded_results` pins the counts.
- `deltas.json`: `result-trimmed-once`. No file under `expected/`, `cases.json` or `MANIFEST.json` was edited.
- `runner_real.rs` (unix only): the two-read child now answers `o1\no2`; new `a_token_split_across_two_reads_keeps_its_space_on_each_stream`; the 60-read window is checked against the last 50 chunks concatenated and trimmed once.
- The todo moved to `completed/` with a `## Resolution (2026-11-29)`.

## Verification (this Windows machine, HEAD ac1d6b31f)

- RED before the production change: `golden_runner_replays_every_case` failed, "10 of 93 cases differ from the TS golden" (first shown: `runner-tracer-legendary-list`, error text `[...][cli] INFO: fetching` against wanted `[...]\n[cli] INFO: fetching\n`; the observer-dedup and 66.1 MH-4 characterization cases also shown). The golden failure list prints only the first 5, so `runner-transcript-nile-json-split` is not named in the captured text; the count of 10 matches the pinned 10 changed error-text cases, which include it.
- `cargo test -p gamelib-launch --test golden_runner`: 25 passed (baseline 19, +5 chunk_oracle unit tests, +1 count pin).
- `cargo test -p gamelib-launch --lib runner::`: 68 passed (baseline 66; one test replaced, two added, plus the chunk_callback test).
- Pinned counts measured equal to the planning figures: 5 result strings in 4 cases, 11 error-handler texts in 10 cases.
- `cargo fmt -p gamelib-launch --check`: clean. `cargo +1.99.1 clippy -p gamelib-launch --all-targets`: 0 warnings.
- `push_trimmed` appears nowhere outside comments; `trimmed_text()` has 4 non-comment uses in call_runner.rs; chunk_oracle has 0 `gamelib_` references; `deltas.json` is valid JSON.
- `pnpm -s planning-gates`: 12/12.
- Whole crate `cargo test -p gamelib-launch --no-fail-fast`: every binary green except one lib test (see Deferred Issues).

## Deviations from Plan

None to the fix. One note: Task 1 recorded no separate guard mutation run beyond the RED run (the plan names the RED run as the guard mutation).

## Deferred Issues

- `tests::the_prepare_op_answers_the_reply_with_its_log_over_a_context_with_no_tools` (`src/lib.rs:1296`) fails on this Windows machine: it asserts the log text contains "System information could not be read." but the log now carries `CPU: ... Memory: 0 B` system info. That is sibling 261129-adp's change (a failed system read now falls back instead of failing), not this item's: this item touches no system-info code. Out of scope here, left unfixed.

## Owed to CI / live checks

- `runner_real.rs` is `#![cfg(unix)]`: its edits compiled and ran nowhere on this machine (no Linux target, no WSL). The ubuntu and macOS legs of `rust-test.yml` are its gate, and it has not been compiled at all here, so a typo would surface only there.
- No live-app run was made.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

- chunk_oracle/mod.rs, SUMMARY and the completed todo exist; commits f5840b8b2, c2b3e0773, ac1d6b31f are in `git log`.
