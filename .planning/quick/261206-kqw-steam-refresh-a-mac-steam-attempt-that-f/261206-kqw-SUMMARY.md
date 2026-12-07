---
phase: quick-261206-kqw
plan: 01
subsystem: steam
tags: [steam, refresh, rust, golden-replay, mac-steam]
requires: []
provides:
  - "A Steam Refresh emits steamSyncStatus syncing at most once; a Mac Steam fallback to CM reads the Refresh inputs once"
affects: [gamelib-steamsvc]
tech-stack:
  added: []
  patterns:
    - "a private Carry value threaded explicitly from the Mac Steam attempt to the CM attempt (no interior mutability on Run)"
    - "a recorded difference replayed through one named rule plus a deltas.json reason, with a guard test (third rule: single_syncing_emits)"
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json
    - .planning/todos/completed/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md
key-decisions:
  - "Reuse the Mac attempt's inputs on the CM fallback: every consumer (compare-and-set, owner merge) already tolerates inputs older than the apply"
  - "Goldens not re-recorded (oracle retired): 13 deltas.json reasons and the single_syncing_emits rule"
requirements-completed: ["quick:261206-kqw"]
status: complete
commits: 5
plan_head_before: 37cc2950628b0e5984044259788d3f9ffd88de12
plan_head_after: a6f037a48b50549051681c9cf10de1c4b52a4e0b
actuals:
  tokens: 14000
  tasks: 3
  commits: 5
---

# Phase quick-261206-kqw Plan 01: Refresh syncing once, inputs once Summary

A Mac Steam Refresh that falls back to CM now emits `syncing, idle` (was `syncing, syncing, idle`) and reads its inputs once, through a private `Carry` handed from `try_mac` to `sync_cm`.

## Commits

- `783a780e1` test: single_syncing_emits rule, SINGLE_SYNCING_DELTAS, 13 deltas.json reasons, extended guard (RED)
- `d0c951242` fix: the `Carry { syncing }` threading; `sync_cm` emits `syncing` only when the Mac attempt did not
- `40b055f4d` test: counting inputs builder in every replayed case and the `expected_reads` pin (RED)
- `ab8a8e9ab` fix: `Carry.built`; the CM attempt reuses the Mac attempt's inputs, and reads afresh only when the Mac read failed
- `a6f037a48` docs: todo moved to `completed/` with a Resolution

`actuals.commits` counts only these five. `git rev-list --count plan_head_before..plan_head_after` is 12 because other sessions committed to `main` in the same window.

## What changed

- `refresh.rs`: private `Carry` (`syncing`, `built`), `MacSource` and boxed `MacFallback`. No `pub` line changed (0 changed `pub` lines against `3ff117968`).
- RED check, task 1: exactly the 13 fallback cases failed on emits. RED check, task 2: exactly the 12 two-call fallback cases failed on read count (2, expected 1).
- `golden_refresh`: 10 passed, `compared 41 floor 42`. Only `deltas.json` differs under `tests/fixtures/golden` (23 sorted keys, 13 naming 261206-kqw).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] clippy `result_large_err` on `try_mac`**
- **Found during:** Task 2 clippy check
- **Issue:** `Result<ExecResult, MacFallback>` carried a 152-byte `Err` (clippy count 1, baseline 0)
- **Fix:** `try_mac` returns `Result<ExecResult, Box<MacFallback>>`
- **Files modified:** `src-tauri/crates/gamelib-steamsvc/src/refresh.rs`
- **Commit:** `ab8a8e9ab` (folded in before the commit, so clippy is 0)

### Notes

- The pre-quick base in the plan's verify commands is `3ff117968`; the executor started at `37cc29506`. Both are used as stated and neither changes a result.
- The step-0 whole-crate baseline run overlapped my first `deltas.json` edit, so its `golden_refresh` guard showed 1 failed; every other test passed. The clean totals are the GREEN ones below.

## Evidence

- Step 0 (before the edit): clippy 0 warnings on `gamelib-steamsvc`; crate tests all `ok` apart from the guard overlap noted above.
- Final: crate 176 passed, 0 failed across 24 test binaries; clippy 0; `cargo fmt --check` clean; `pnpm planning-gates` 12/12; todo frontmatter byte-identical (first 11 lines); the todo commit holds exactly the pending (deleted) and completed paths.
- Not run: no live check. The 90.2 live gate's Mac items, if run, would show a single `syncing`.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

- `refresh.rs`, `golden_refresh.rs`, `deltas.json` and the completed todo exist.
- Commits `783a780e1`, `d0c951242`, `40b055f4d`, `ab8a8e9ab`, `a6f037a48` are ancestors of HEAD.
