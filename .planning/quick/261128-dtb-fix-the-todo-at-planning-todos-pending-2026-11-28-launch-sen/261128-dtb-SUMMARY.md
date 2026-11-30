---
phase: quick-261128-dtb
plan: 01
subsystem: launch-funnel
tags: [rust, funnel, golden-delta, renderer, cloud-saves]
status: complete
commits: 3
plan_head_before: 4d667aa9a831435f2211696762434aa3108ef6de
plan_head_after: 1f0020bb7a6d5c24049a53afb9afe95f3d09d253
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs
    - src-tauri/crates/gamelib-launch/tests/funnel.rs
    - src-tauri/crates/gamelib-launch/tests/single_flight.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
    - src/frontend/state/libraryState.ts
    - src/frontend/state/__tests__/libraryState.test.ts
  moved:
    - .planning/todos/completed/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md
actuals:
  tasks: 3
  commits: 3
---

# Phase quick-261128-dtb Plan 01: Save upload announced with syncing-saves alone

The funnel no longer sends `done` before the cloud-saves upload's `syncing-saves`, and the renderer's `handleGameStatus` now lets `syncing-saves` replace a `playing` entry, so a finished game reads Playing, Syncing Saves, then idle.

## Commits

- `9e2ed9c6c` Task 1: funnel fix, golden delta `save-upload-sends-no-first-done`, both replay drops, new test.
- `9cf646349` Task 2: renderer replace-list gains `syncing-saves`, hot-path test.
- `1f0020bb7` Task 3: todo moved to `completed/` with Resolution.

## Measured counts

| Suite | PRE | RED | GREEN |
| --- | --- | --- | --- |
| `--test funnel` | 12 | 10 pass, 3 fail | 13 |
| `--test single_flight` | 13 | 12 pass, 1 fail | 13 |
| `--lib funnel::` | 22 | n/a | 22 |
| `libraryState.test.ts` | 51 | 51 pass, 1 fail (new test) | 52 |
| sleep-assertion + play-latch | 36 | n/a | 36 |

RED (Rust): exactly the four predicted tests failed: the new test, `golden_funnel_compared_at_its_floor`, `a_rejected_gog_playtime_post_still_uploads_the_saves`, and `golden_single_flight_compared_at_its_floor`. Clippy (`+1.99.1`, `-D warnings`), `cargo fmt --check`, prettier, ESLint (0 errors, 10 warnings, no new), `pnpm codecheck` and `pnpm planning-gates` (12/12) are clean.

Guard mutations run: restoring the `done` send in `run.rs` failed the new test, the floor test and dta's pairwise-05 test; disabling the drop in `single_flight.rs` failed `golden_single_flight_compared_at_its_floor`. Both files restored afterward.

## Deviations from Plan

Key counts differ by one from the plan, as the caller warned: `golden/funnel/deltas.json` has 12 keys now (11 at dta plus the new one; dt7 added an unplanned delta), `golden/single_flight/deltas.json` is still `{}`. The only fixture changed since the batch base is `golden/funnel/deltas.json`. The plan's own check string was run against `4d667aa9a` as well as `a832fa684`. No recorded `expected/`, `cases.json` or `MANIFEST.json` byte moved. `cargo fmt` reformatted my additions to `tests/funnel.rs` once; no logic change. dta's pairwise-05 test needed no edit (it already reads its tail through `expected_events`).

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

All three commits found in `git log`; the completed todo exists and the pending path is gone.
