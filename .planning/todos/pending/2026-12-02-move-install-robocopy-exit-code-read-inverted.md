---
created: 2026-12-02T05:10:00.000Z
title: "Windows move-install reads robocopy's exit code inverted: success logs an error and failure logs Finished Moving, and the move answers done either way"
area: legendary
files:
  - src/backend/utils.ts:826-885 (moveOnWindows)
  - src-tauri/crates/gamelib-launch/src/move_install.rs (move_on_windows, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/move--windows--robocopy-code-0-logs-the-stderr-as-an-error-and-is-done.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/move--windows--robocopy-code-8-is-still-done.json
severity: major
platform: windows
ready: live-gate
---

## Problem

Recorded by the 91-09 move golden, copied by 91-16 (D-15). `moveOnWindows` logs `Finished Moving <title>` when robocopy's exit code is not 0 and `Error: <stderr>` when it is 0, which is the opposite of robocopy's convention (0 is "nothing copied, no failure", 1 is "files copied", 8 and up are failures). It then answers `{ status: 'done' }` and records the new install path whatever the code was, so a robocopy that failed outright (code 8, access denied) leaves the library pointing at a destination that holds nothing, while the old folder is still where it was.

## Solution

Not part of the port. Read the code with robocopy's bit meaning (below 8 is success, 8 and up fails), answer `error` for a failure without recording the new path, and update the two golden cases and the replay in the same step. Check on the Windows machine with a real robocopy (a code 1 move, a code 0 re-run, a code 8 into a folder the user cannot write): the goldens are synthetic, and the exit codes are a live fact (Phase 99).
