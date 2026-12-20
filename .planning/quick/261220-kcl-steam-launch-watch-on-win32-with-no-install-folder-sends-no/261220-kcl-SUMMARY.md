---
phase: quick-261220-kcl
plan: 01
subsystem: steam-launch
tags: [rust, gamelib-steamlaunch, win32, golden]
requires: []
provides:
  - "win32 launch watch with no install folder sends [launching, done]"
affects: [src-tauri/crates/gamelib-steamlaunch]
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/watch--win32-no-install-folder.json
    - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/deltas.json
key-decisions:
  - "The win32 decision stays after the folder resolve; only the end-flag emulation is removed, so other recordings keep their rust-call order"
  - "A claim that lands after the run has ended still sends nothing; the release keeps terminalSent false"
commits: 3
plan_head_before: 1f0b13fe848ed46ef28c6b6ae4f4ebb17b7539a5
plan_head_after: fdab531f47de96a8ec6cd390ab0e7310c5a3c133
actuals:
  tokens: 1523
  tasks: 2
  commits: 3
duration: ~3 min
completed: 2026-12-20
status: complete
---

# Quick 261220-kcl: win32 launch watch with no install folder Summary

A win32 Steam launch watch whose install folder does not resolve now sends `launching` then `done`, as
the posix case does; before, it sent no frame.

## Tasks

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 (RED) | `6dd7b94242` | Re-recorded the case: two poller reads, emits and bus `[launching, done]` |
| 1 (GREEN) | `fb8c83ab2c` | Removed the end-flag emulation in `Watch::search` |
| 2 | `fdab531f47` | `deltas.json` entry and module doc correction |

## Verification

- RED: the amended case failed on the old code. The Rust made the release where the second
  `steampoll_running_last_app_id` read was recorded, and `emits` and `bus` were `[]`.
- GREEN: the `golden_launch_watch` tests pass (3 test functions, all cases).
- `cargo test -p gamelib-steamlaunch`: 232 passed, 0 failed.
- `cargo fmt -p gamelib-steamlaunch -- --check` and clippy `-D warnings` on the crate: clean.
- Every plan grep and Python gate printed its expected value.
- Prettier check omitted, as the plan states (fixtures ignored, no Rust parser). The pre-commit hook
  also skipped it because the worktree has no `node_modules`.

## Deviations from Plan

None in the code. Task 1 was committed as two commits (RED test, then fix), following the TDD flow.

## What is left

- The todo `.planning/todos/pending/2026-12-05-steam-watch-win32-no-install-folder-sends-no-frame.md`
  is not moved (left to the orchestrator).
- Not checked live on Windows; the evidence is the golden replay.

## Self-Check: PASSED

The three modified files and commits `6dd7b94242`, `fb8c83ab2c`, `fdab531f47` are present on the
worktree branch.
