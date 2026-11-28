---
phase: quick-261128-dtc
plan: 01
subsystem: gamelib-launch funnel play time
tags: [launch, playtime, golden, rounding]
status: complete
commits: 3
plan_head_before: 1f0020bb7a6d5c24049a53afb9afe95f3d09d253
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs
    - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
    - src-tauri/crates/gamelib-launch/src/funnel/session.rs
    - src-tauri/crates/gamelib-launch/src/game/readopt.rs
    - src-tauri/crates/gamelib-launch/tests/funnel.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
decisions:
  - "Round (half up) rather than floor the stored total; NOT yet confirmed by the user, own commit b9064a3f8"
---

# Phase quick-261128-dtc Plan 01: play time counts from the launch hook, and rounds Summary

Every play-time write (the tail's `lastPlayed`/`totalPlayed`, the GOG post, the quit-kill, the re-adopted game) now counts from the launch hook's instant, and the stored total rounds the session to the nearest minute instead of flooring it.

## Commits

| Task | Commit | What |
|------|--------|------|
| 1 | `1176b1d86` | Start moved to the launch hook; `preLaunchMs` timing seam; two tests over `funnel--pairwise-05` |
| 2 | `b9064a3f8` | Rounding, delta `total-played-rounds-to-the-nearest-minute`, one test |
| 3 | (see below) | Todo moved to `completed/` with Resolution |

`commits: 3` counted from the ledger base `1f0020bb7` once Task 3's docs commit landed (2 code commits measured before it).

## Decision for the user to confirm

**Round, half up, instead of floor** is a decision the user has not yet confirmed. It lives alone in `b9064a3f8` (its message names it a decision), so `git revert b9064a3f8` removes it without touching the start move. The todo's Resolution states it as a decision too. A 90 s session now stores 2 minutes (was 1).

## Test counts (PRE measured after dtb landed, then after each task)

| Suite | PRE | After Task 1 | After Task 2 |
|-------|-----|--------------|--------------|
| `--test funnel` | 13 | 15 | 16 |
| `--lib funnel::` | 22 | 22 | 22 |
| `--test single_flight` | 13 | 13 | 13 |
| `--test readopt` | 17 | 17 | 17 |
| `--test stub_game` | 15 | 15 | 15 |

clippy (`+1.99.1`, `-D warnings`) and `cargo fmt --check` exit 0 after each task.

## RED observed

- Task 1 (seam + two tests only): exactly `the_played_time_counts_from_the_launch_hook_not_from_the_pre_launch_work` (total 123 vs 121) and `the_gog_playtime_post_counts_from_the_launch_hook` failed; 13 others passed.
- Task 2 (reshape + delta + test only): 8 failed (the new test, `the_tracer_replays_in_the_ts_order`, `golden_funnel_compared_at_its_floor`, Task 1's start test, `a_rejected_after_script_is_logged_and_the_tail_runs`, both dta tests, dtb's cloud-saves test); 8 passed, including the GOG post test, the manifest/delta-reason tests and the cases that never reach the tail.

## Guard mutations run

- Passing `launch_started_at_ms` back to `record_session_end`: `the_played_time_counts_from_the_launch_hook_not_from_the_pre_launch_work` fails (14 passed, 1 failed). Restored.
- Putting `.floor()` back in `record_session_end`: 8 of 16 funnel tests fail. Restored.

## Deviations from Plan

- `golden/funnel/deltas.json` held 12 keys before this item (dt7 added one unplanned), so it holds 13 after, not the plan's 12. No other effect.
- The delta prose does not state the "46 cases" count; it says the rounding applies to the recorded 90 s sessions. The replay itself asserts the floor for every case, so the count is enforced by the test, not asserted in prose.
- Graph refresh (`graphify update .`) ran last; `graphify-out/` is gitignored, nothing staged.

Otherwise the plan was executed as written. No recorded `expected/`, `cases.json`, `MANIFEST.json` or single_flight `deltas.json` byte changed (only `golden/funnel/deltas.json`).

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

Commits `1176b1d86` and `b9064a3f8` exist; the five source/test paths and `deltas.json` are modified as listed; the completed todo exists.
