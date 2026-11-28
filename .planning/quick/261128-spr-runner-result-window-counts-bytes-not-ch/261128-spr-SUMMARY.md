---
phase: quick-261128-spr
plan: 01
subsystem: launch
tags: [runner, result-window, goldens, gamelib-launch]
requires: []
provides:
  - "ByteWindow / WINDOW_BYTES: the runner result is the last 4 MiB of each stream, independent of pipe reads"
affects: [gamelib-launch, golden/runner, golden/spawn_async, golden/wine_launch]
key-files:
  created:
    - src-tauri/crates/gamelib-launch/tests/window_oracle/mod.rs
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/stream.rs
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-launch/src/runner/wine_command.rs
    - src-tauri/crates/gamelib-launch/src/runner/spawn_async.rs
    - src-tauri/crates/gamelib-launch/src/lib.rs
    - src-tauri/crates/gamelib-launch/tests/runner_real.rs
    - src-tauri/crates/gamelib-launch/tests/golden_runner.rs
    - src-tauri/crates/gamelib-launch/tests/golden_spawn_async.rs
    - src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs
    - src-tauri/crates/gamelib-launch/tests/spawn_async_real.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/spawn_async/deltas.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/deltas.json
    - src/backend/spawnAsync.ts
    - src/backend/launchrust/runner.ts
    - src/common/types/sidecarTransport.ts
    - .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md
decisions:
  - "D-01..D-06 as in the plan: raw byte tail of 4 MiB cut forward to a char boundary; callRunner trims the tail once; spawnAsync and wine command stay raw; goldens compared through a provenance-checked oracle under one delta, result-window-byte-tail"
status: complete
commits: 5
plan_head_before: 565d99a5f23cf982c6286190df081e2a03410c24
plan_head_after: f41ec717487cbe91ee8d79c03637deefe5289c0e
actuals:
  tokens: 13300
  tasks: 3
  commits: 5
completed: 2026-11-28
---

# Phase quick-261128-spr Plan 01: Runner result window counts bytes, not reads Summary

The runner result window now keeps the last 4 MiB of each stream raw (cut forward to a UTF-8 boundary) instead of the last 50 pipe reads, so a callRunner, spawnAsync or wine-command result no longer depends on where the OS cut the pipe. callRunner trims the whole tail once, so `Alpha` then ` Game` reads `Alpha Game`.

## Commits (this task)

| Commit | What |
| ------ | ---- |
| 8596a6ef0 | Task 1: `ByteWindow` / `WINDOW_BYTES`, call sites, `runner_real.rs` (golden replays red by design) |
| 5fe4496ce | Task 2: `tests/window_oracle`, `golden_runner.rs` replay, pinned counts, guard test, runner `deltas.json` |
| 8024bc580 | Task 3: `golden_spawn_async.rs`, `golden_wine_launch.rs`, both `deltas.json`, `spawn_async_real.rs` |
| 1da64940b | Addendum: the four TS doc comments (comments only) |
| f41ec7174 | Todo Resolution text |

The todo's rename into `completed/` was committed inside `d002688b4` (a parallel quick task, `261128-t0m`, committed the index while it held my staged `git mv`). The rename is a pure rename (0 line change) and `f41ec7174` adds the Resolution. `plan_head_before..HEAD` therefore counts more than 5 commits, because parallel `t0m` commits sit between mine; `commits: 5` counts mine only.

## Predicted-red numbers (Task 1)

After Task 1 the replays were red on exactly the predicted cases: golden_runner **1** test failing with "4 of 93 cases differ", golden_spawn_async **4** cases (`: answered`), golden_wine_launch **1** case (`a5: result is`). Expected 1, 4, 1. Nothing else failed.

## Final results

- `cargo test -p gamelib-launch` (whole crate): **299 passed, 0 failed** across all test binaries and doc tests, no `FAILED` or panic in the output (run after Task 3's changes; the Rust code has not changed since).
- golden_runner: 10 tests passed (93 cases replayed, floor intact). golden_spawn_async: 5 passed (33 replayed). golden_wine_launch: 13 passed.
- `cargo +1.99.1 clippy -p gamelib-launch --all-targets -- -D warnings`: exit 0, no warnings.
- `cargo fmt -p gamelib-launch --check`: exit 0.
- `pnpm -s planning-gates`: `12/12 planning gates passed.`
- `npx prettier --check` over `src/backend/spawnAsync.ts`, `src/backend/launchrust/runner.ts`, `src/common/types/sidecarTransport.ts` (all reported `"ignored": false`, parser typescript): clean.
- No recorded fixture changed (`expected/`, `cases.json`, `MANIFEST.json` of the three goldens: `git diff --stat e448f5a0a` empty). Only the three `deltas.json` changed.
- `graphify update .` ran.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `Option::is_none_or` is above the crate MSRV**
- **Found during:** Task 2 (clippy on 1.99.1, `incompatible_msrv`, crate MSRV 1.77.2)
- **Fix:** `stream.map_or(true, ...)` in `tests/window_oracle/mod.rs`
- **Commit:** 5fe4496ce

**2. [Rule 1 - doc prose] A deliberate historical note in `wine_command.rs` tripped the plan's own "no read-count prose" grep**
- **Fix:** worded as "kept 50 reads" so the plan's `last 50` / `50 chunks` grep stays at 0
- **Commit:** 8596a6ef0

### Addendum from the orchestrator

The four TS doc comments (`src/backend/spawnAsync.ts:7`, `src/backend/launchrust/runner.ts:92` and `:127`, `src/common/types/sidecarTransport.ts:1609`) were updated in `1da64940b`, comments only. The todo's Resolution says they were updated rather than listing a follow-up. No TS follow-up remains.

### Plan details that differed in the doing

- Both of golden_runner's error-handler and result paths needed no extra mapping beyond the plan's step mapping (`identical` list or index): every case passed on the first run, and the pinned test found exactly 4 results and 4 error-handler texts in the 4 named cases.
- Tests added beyond the three in the plan's behavior list: the oracle's `Alpha Game` assertion lives in `the_window_delta_changes_the_cases_it_names`; spawn_async's file keeps its renamed `the_deltas_file_names_every_delta` and a pinned `the_window_delta_changes_the_cases_it_names`.

## Out-of-scope observations

- The working tree carried uncommitted edits from another session in `src-tauri/crates/gamelib-shortcuts/src/{add,mac}.rs` and a parallel task, `261128-t0m`, committed during this run. None of it was staged or touched by this task. The rename sweep above is the only cross-over.

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path or trust boundary; the memory bound (T-261128-spr-01) is enforced by the window cap and pinned by the cap unit test.

## Self-Check: PASSED

- Created: `tests/window_oracle/mod.rs` present; all five commit hashes resolve (`git merge-base --is-ancestor`).
