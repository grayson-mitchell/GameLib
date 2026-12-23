---
phase: quick-261223-hqo
plan: 01
subsystem: gamelib-launch (install mover)
tags: [move, records, rust, CR-01]
requires: []
provides:
  - one in-progress move record per (runner, app name, destination)
  - MoveRecord::complete() settling a game's other records after a finished move
affects: [gamelib-launch move_install, move_record]
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/move_record.rs
    - src-tauri/crates/gamelib-launch/src/move_install.rs
    - src-tauri/crates/gamelib-launch/tests/move_install_real.rs
decisions:
  - "USER DECISION: one in-progress move record per destination folder, not one per game, and not 'refuse the second move until the first is finished'"
  - "No back-compat for the one-per-game file (no users yet): it never vouches and is deleted by the game's next finished move"
status: complete
actuals:
  tokens: 14000
  tasks: 2
  commits: 4
plan_head_before: 99ced9efa215a14c3318f45d962b90931be699e0
plan_head_after: 3c9d4f2a24b060730133920fe07a7d6d86a5052f
completed: 2026-12-23
---

# Phase quick-261223-hqo Plan 01: One in-progress move record per destination Summary

A game now keeps one move record per destination folder, so a second move of it to a different folder no longer
overwrites the first attempt's record, and a later move into either leftover resumes.

## The user's design decision

**One record per DESTINATION, not one per game.** The todo's other option, refusing the second move until the first is
finished or cleared, was not chosen and was not built.

## What changed

- `move_record.rs`: `MoveRecord::file()` is now `moves-in-progress/<runner>-<safe app name>-<hash>.json`. `<hash>` is
  the first 6 bytes of SHA-256 over the app name, a NUL byte and the destination text as recorded, as 12 lowercase hex
  characters. The source is not in the name, so re-basing keeps the file. Pinned by a test
  (`legendary-app-1e2ca8547c4c.json` for `/x/new/app`, `legendary-app-75bf777116ad.json` for `/x/other/app`).
- `MoveRecord::complete()` runs at the three finished-move points (the `mv` and rsync arms of `move_on_unix`, and
  `move_on_windows`). It removes its own record. Of the game's other records, one whose destination is the folder just
  left is removed, and one whose source is the folder just left is rewritten with the new folder as its source. Last it
  removes the folder if empty. Other games' and other runners' records and unparseable files are left byte for byte.
  The scan reads at most `MOVE_RECORDS_SCAN_CAP` (1,024) entries, ignores every filesystem error, and adds no log line,
  spawn, task or timer.
- A failed move still calls `clear()` only for its own destination's record (`forget_if_nothing_arrived`).
- The CR-01 / T-98.2-40 checks are untouched: `matches()` still compares runner, app, source and destination.

## Old shape

The one-per-game `<runner>-<name>.json` is not migrated (no users yet). Its name lacks the hash, so `matches()` never
reads it and it never vouches for a destination. The game's next finished move deletes it.

## Tests

| Run | Baseline | Now |
| --- | --- | --- |
| `gamelib-launch --lib -- move_install:: move_record::` | 29 | 35 (new: name pin, two-destinations, old-shape, re-base, old-shape delete, resume-from-new-folder) |
| `gamelib-launch --test move_install_real` | 18 | 19 |
| `gamelib-legendary --test golden_move` | 18 | 18 |
| clippy `-D warnings`, gamelib-launch all targets | clean | clean |
| rustfmt on the three files | clean | clean |

Tests were written first and failed for the stated reasons (record count 1 instead of 2, the old-shape file vouching,
the other leftover's record keeping the old source). The Task 2 RED commit carries a stub `complete()` that only
clears its own record, so the RED state is behavioural, not a compile error.

## Deviations from Plan

None in behaviour. Two small notes:

- **[Rule 1 - lint]** Clippy (`if_same_then_else`) flagged two branches in `settle()` with identical bodies; merged into
  one `||` condition. No behaviour change.
- The `Arriving` test mover now writes `a.bin` into its rsync destination (last argument) as the plan said; for the
  existing single-destination tests that is the same folder as before.

## Not covered (for the orchestrator to route)

- The todo's "surface the leftover to the user" half (a notice at boot or in the game's settings) needs frontend and
  locale work this task was barred from.
- Records of a game that is uninstalled are left in place.
- Not run: nothing from the plan was skipped. The real-filesystem tests use a fake robocopy, as before; the live
  Windows check remains Phase 99's.

## Commits

- 1175da5da7 test: a second move elsewhere keeps the first attempt's record (RED)
- 6496f9808a fix: keep one in-progress move record per destination
- f80561eefc test: a finished move re-bases the game's other records (RED)
- 3c9d4f2a24 fix: a finished move re-bases the game's other move records

## Self-Check: PASSED
