---
phase: quick-261230-scz
plan: 01
subsystem: gamelib-launch (install move)
tags: [rsync, move, leftover, data-safety]
requires: []
provides:
  - "move_partial::is_partial and find_partials: the one rule for what a killed rsync had not finished"
  - "MoveRecord::started: the date of a matching record, kept across a re-base"
affects: [Finish move, Delete leftover]
tech-stack:
  added: []
  patterns: ["a record file's date judges which destination files are unfinished"]
key-files:
  created:
    - src-tauri/crates/gamelib-launch/src/move_partial.rs
  modified:
    - src-tauri/crates/gamelib-launch/src/lib.rs
    - src-tauri/crates/gamelib-launch/src/move_record.rs
    - src-tauri/crates/gamelib-launch/src/move_install.rs
    - src-tauri/crates/gamelib-launch/src/move_leftover.rs
    - src-tauri/crates/gamelib-launch/tests/move_install_real.rs
decisions:
  - "The partial-file walk does not enter a destination folder whose source counterpart is a link or a file"
requirements: [QUICK-261230-scz]
completed: 2026-12-30
status: complete
commits: 2
plan_head_before: 5c7406437ae90213cdf19f93d7c6d873f8955fa2
plan_head_after: 358966dfca020be2143b940d5acd5b5e592f1691
actuals:
  tokens: 13400
  tasks: 2
  commits: 2
---

# Quick 261230-scz: rsync partial temp files after an interrupted move Summary

Finish move now removes the hidden temp files a killed rsync left in the destination, and Delete leftover no longer copies
them into the installed game. Both use one rule in `move_partial.rs`, and every condition of it must hold.

## What changed

- `move_partial.rs` (new): `is_partial` (unix only; regular file; `.name.` plus 6 or 10 ASCII letters or digits; a real
  file of at least that size beside it or in the other tree; not older than the record) and `find_partials`.
- `MoveRecord::started`: the record file's date, only when the record matches. A re-base keeps that date; a plain write
  refreshes it.
- `move_on_unix`: removes the temp files before the probe, in one `remove_tree` call with the destination as trust root.
  Nothing happens without a matching record, or when another known install is in the destination. A refused or failed
  removal logs one warning and the move goes on.
- `put_back_missing` takes `started` and skips those files; `remove_leftover` reads it from the leftover's record.
- No frontend, locale, IPC or shell change. The Windows mover is unchanged.

## Commits

- `0e67bd4bae` fix(261230-scz): remove rsync's partial temp files when finishing a move
- `358966dfca` fix(261230-scz): keep rsync's partial temp files out of Delete leftover's put-back

## Tests

| Run | Before | After Task 1 | After Task 2 |
| --- | --- | --- | --- |
| `gamelib-launch --lib move_` | 67 | 85 | 91 |
| `--test move_install_real` | 20 | 22 | 22 |
| whole `gamelib-launch` package | 670 | not run | 696 |

0 failed, 0 ignored. `cargo fmt --check` and `cargo clippy --all-targets --no-deps -D warnings` are clean on macOS. Only
`.rs` files were written, so there is no prettier check. Windows and Linux were not built or run here.

RED was seen before each implementation: Task 1 had 9 lib and 2 integration tests failing against stubs, Task 2 had 3
failing. The Task 2 keep-the-file tests passed before the change, as they should.

## Deviations from Plan

No condition of `is_partial` was loosened; the plan's rule works as written.

1. **[Rule 2 - safety] One tightening in the walk.** The plan did not say what to do with a real destination folder whose
   source counterpart is a link: looking there for the "real file" would follow the link. The walk skips such a folder, so
   its files are kept. It has its own test.
2. **Refused/failed test.** `ScriptedMover` answers every delete the same way, which would also warn about the old folder.
   The test uses a small wrapper that fails only the first delete.
3. **One commit per task,** as the orchestrator asked, so there are no separate RED commits.
4. `graphify update .` was skipped on instruction (the orchestrator runs it after the merge). STATE.md and ROADMAP.md
   were not touched, and this SUMMARY is not committed.

The pre-commit hook printed that it skipped its prettier check (the worktree has no `node_modules`); only `.rs` files
were committed.

## Known limit

If removing a temp file fails during a resume, the record is then rewritten with a new date, so that file counts as older
from then on and stays. This errs toward keeping a file, like the cases the plan accepted in T-scz-08.

## Still owed

Live check on macOS, not done here: interrupt a real move with SIGKILL to rsync (a terminated openrsync tidies up after
itself), confirm with `ls -A` that a temp file is at the destination, then Finish move once and, from a second
interruption, Delete leftover once, and look for the temp file in the install.

## Self-Check: PASSED

Both commits are ancestors of HEAD, all six source files exist, and `src-tauri/target/scz` is deleted.
