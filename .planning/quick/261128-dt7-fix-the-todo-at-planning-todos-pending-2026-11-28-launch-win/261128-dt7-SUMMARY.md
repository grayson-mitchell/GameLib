---
phase: quick-261128-dt7
plan: 01
subsystem: gamelib-launch funnel
tags: [launch, wine-check, release, golden]
status: complete
commits: 2
plan_head_before: a832fa684
plan_head_after: 238abf36c
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs
    - src-tauri/crates/gamelib-launch/src/hooks.rs
    - src-tauri/crates/gamelib-launch/tests/funnel.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
    - .planning/todos/completed/2026-11-28-launch-wine-check-and-persist-failures-escape-the-launch-with-nothing-released.md
---

# Quick 261128-dt7: a failed Wine check, wine-settings write or bottle-wine persist ends the launch like a failed engine step

`end_before_launch` (release the display-sleep blocker, send `done`, close the per-game log) now serves the engine-step failure, the refused engine, the not-ok Wine check and the one Err arm of the Wine-check block. The Err texts are unchanged.

## Commits

- `e0c9559f8` fix: the funnel, the persist test double, three tests, and one documented delta.
- `238abf36c` docs: the todo moved to `completed/` (git mv) with its Resolution.

## Tests

- RED observed first: the 3 new tests failed, the 5 old ones passed.
- After: `--test funnel` 8 passed (5 before), `--lib funnel::` 22 (unchanged), `--test single_flight` 13 (unchanged), clippy `-D warnings` and `cargo fmt --check` clean.

## Deviations from Plan

**1. [Rule 1 - Bug in plan premise] A golden case does reach the Wine-check Err exit.**
- **Found during:** Task 1, first run of `golden_funnel_compared_at_its_floor` after the fix.
- **Issue:** The plan said no golden case covers these exits and that `deltas.json` must stay untouched. One case (`launcher.engineStep--...-the-wine-check-runs-as-today-no-overlay-no-release`) scripts no answer for `launch_check_wine_before_launch`, so the recorder's check rejected and the golden ends there with nothing released. The fix changes that transcript.
- **Fix:** Added the documented delta `wine-check-failure-ends-like-an-engine-step-failure` to `golden/funnel/deltas.json`. `expected_events` in `tests/funnel.rs` appends the four release events (the engine-throws golden's tail, retargeted to the case's app name) when a golden ends at a rejected check. No `expected/`, `cases.json` or `MANIFEST.json` file is edited (verified with `git diff --quiet`). The plan's "no fixture edited" guard therefore holds for the recorded transcripts but not for `deltas.json`.
- **Commit:** `e0c9559f8`

**2. [Rule 1] clippy `redundant_closure` in the new test helper** fixed (`.position(is_failing_event)`).

## Notes for review

- The "59 golden cases replay unchanged" claim in the plan is true for 58 cases byte for byte, and for the 59th through the new delta.
- `pnpm -s planning-gates`: 12/12 passed.
- `graphify update .` was started in the background; `graphify-out/` is gitignored.
- Pre-existing failures: none observed in the named tests.

## Known Stubs

None.

## Self-Check: PASSED

Commits `e0c9559f8` and `238abf36c` exist; run.rs, hooks.rs, tests/funnel.rs and the completed todo exist.
