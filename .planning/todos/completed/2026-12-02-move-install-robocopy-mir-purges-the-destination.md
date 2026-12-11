---
created: 2026-12-02T05:10:00.000Z
title: "Windows move-install passes robocopy /MIR with /MOVE, so files already in the destination folder that the install does not have are deleted"
area: legendary
files:
  - src/backend/utils.ts:826-885 (moveOnWindows, the `/MOVE /MIR /NJH /NJS /NDL` arguments)
  - src-tauri/crates/gamelib-launch/src/move_install.rs (move_on_windows, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/move--windows--robocopy-code-1-logs-finished-moving.json
severity: major
platform: windows
ready: live-gate
---

## Problem

Recorded by the 91-09 move golden, copied by 91-16 (D-15, threat T-91-37, accepted). The robocopy call is `robocopy <old> <new> /MOVE /MIR /NJH /NJS /NDL`. `/MIR` mirrors the source onto the destination, which deletes every file and folder in the destination that the source does not have. The destination is `<folder the user chose>/<install folder name>`, so a user who picks a folder that already holds an install of the same name (an earlier copy, a restored backup, a folder they also keep saves in) loses whatever the old install does not contain. This is a deletion GameLib performs outside gamelib-safety, and the only one left in the move.

## Solution

Not part of the port. Replace `/MIR` with `/E` (copy subfolders, purge nothing) together with `/MOVE`, or refuse a destination that already exists and is not empty, and update the golden argv in the same step. Confirm the behaviour on the Windows machine first (Phase 99 live check): the goldens are synthetic and record only the argv.

## Resolution 2026-12-10

Fixed in fe2f0d0e20 (91.2-20, D-48 D): the argv is `/MOVE /E /NJH /NJS /NDL`, never `/MIR` (pinned in a gamelib-launch unit test; a real-tree test over a fake robocopy proves a file already in the destination survives); delta key move-windows-robocopy-copies-without-purging. The Phase 99 live move on a real Windows robocopy confirms it (D-44).
