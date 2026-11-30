---
phase: quick-261128-dt9
plan: 01
subsystem: launch-funnel
tags: [rust, gamelib-launch, funnel, golden-delta]
status: complete
commits: 2
plan_head_before: da1fdffa5
requirements: ["quick:261128-dt9"]
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs
    - src-tauri/crates/gamelib-launch/tests/funnel.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
    - .planning/todos/completed/2026-11-28-rejected-after-launch-script-skips-the-whole-launch-tail.md
---

# Quick 261128-dt9: after script that cannot be started is logged and the tail runs

An after-launch script that cannot be started now writes one fixed Backend warning, closes the game's log, releases the engine and runs the whole tail (runs-for-me, presence, display blocker, play time, recent game, `done`). The Play answers `done`, not a rejection. Recorded as golden delta `after-script-failure-runs-the-tail`; no recorded fixture edited.

## Commits

- `5116e8884` fix: funnel `finally`, delta, replay reshape, new test
- docs commit: todo moved to `completed/` with Resolution (see orchestrator report for hash)

## Test counts

| Run | PRE (HEAD after dt8) | RED | GREEN |
|-----|----|----|----|
| `--test funnel` | 9 | 8 passed, 2 failed (the new test and `golden_funnel_compared_at_its_floor`) | 10 passed |
| `--lib funnel::` | 22 | - | 22 |
| `--test single_flight` | 13 | - | 13 |

Clippy (`+1.99.1`, `-D warnings`) and `cargo fmt --check` clean. `deltas.json` has 10 keys (9 after dt7/dt8, plus this one; the plan's counts were off by one as the orchestrator warned). Fixture gate: `deltas.json` is the only fixture changed since `a832fa684`.

## Deviations from Plan

None. The plan's key count (9 after the change) was stale because dt7 added an extra delta; measured 10.

Guard mutations were not run separately; RED (delta and tests added before the code change) demonstrated both guards.

## Self-Check: PASSED
