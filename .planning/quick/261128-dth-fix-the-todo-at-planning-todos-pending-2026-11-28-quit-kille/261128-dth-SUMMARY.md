---
phase: quick-261128-dth
plan: 01
subsystem: gamelib-launch
tags: [launch-record, quit-kill, d-31, readopt, funnel]
status: complete
requirements: ["quick:261128-dth"]
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/funnel/session.rs
    - src-tauri/crates/gamelib-launch/src/game/record.rs
    - src-tauri/crates/gamelib-launch/src/game/readopt.rs
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs
    - src-tauri/crates/gamelib-launch/tests/readopt.rs
    - src-tauri/crates/gamelib-launch/tests/stub_game.rs
actuals:
  tasks: 3
  commits: 3
plan_head_before: 250c602d8590551335afda769ee297a4b1187dd9
plan_head_after: d38b4ac97bf5acdbc93b5ac3f335b32d76eeb6d3
---

# Phase quick-261128-dth Plan 01: Quit-killed record with no after script Summary

A launch the quit's kill ends with no after script now has its record removed inside the kill hook and logs no owed claim, on both the re-adopted and the funnel path. A launch that owes a script is unchanged (D-31).

## Commits

- `ab14924f9` fix: re-adopted path (session.rs, record.rs, readopt.rs, tests/readopt.rs)
- `219309a85` fix: funnel tail (run.rs, tests/stub_game.rs)
- `d38b4ac97` docs: todo moved to `completed/` with its Resolution

## What changed

- `quit_killed_record` answers `QuitKilledRecord::Owed(path, Box<LaunchRecord>)` (record carries an after script, rewritten as `quitKilled`) or `OwesNothing(path)` (session releases the record, `mark_quit_killed` calls `remove_record`). Removal is one bounded delete in the existing hook: no spawn, task or timer.
- `owes_after_script()` on `LaunchSessions` and `SessionGuard` picks each tail's line. The same answer holds before and after the hook runs.
- `owed_script`'s `None` arm is untouched, so a record an earlier build left is still cleared at the next start.

## Test counts (PRE then POST)

| Target | PRE | POST |
|---|---|---|
| `--test readopt` | 17 | 18 |
| `--test stub_game` | 15 | 16 |
| `--test funnel` | 18 | 18 |
| `--test single_flight` | 18 | 18 |
| `--lib funnel::` | 22 | 22 |
| `--lib game::record` | 3 | 3 |

RED: `--test readopt` failed only the new test, on `!path.exists()`. `--test stub_game` failed only the new test, on the exact-one short-line assertion (the record was already gone via the shared hook). clippy (`+1.99.1`, `-D warnings`), `cargo fmt --check` and `planning-gates` (12/12) are clean. No fixture changed.

Guard mutations, each caught: always `Owed` (new readopt test fails), always the owed line (new readopt test fails; new funnel test fails), never the owed line (strengthened readopt and funnel tests fail).

## Deviations from Plan

**1. [Rule 1 - Bug] Boxed the `Owed` payload.** Clippy `large_enum_variant` (-D warnings) rejected `Owed(PathBuf, LaunchRecord)` (488 bytes vs 32). Changed to `Owed(PathBuf, Box<LaunchRecord>)`. In ab14924f9.

## Notes for review

- The todo shows in `git` as delete plus add rather than a rename, because the Resolution roughly doubled the file (the history link is by path content, not detected).
- `graphify update .` was started in the background after the final commit; `graphify-out/` is gitignored, nothing staged.
- No threat flags: no new network, auth or file-access surface beyond the existing `remove_record`.

## Self-Check: PASSED

Commits `ab14924f9`, `219309a85` and `d38b4ac97` exist; the completed todo exists and the pending one is gone.
