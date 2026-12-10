---
created: 2026-12-03T12:00:00.000Z
title: "Windows move-install progress sends blank bytes and eta with every robocopy chunk"
area: legendary
files:
  - src/backend/utils.ts:826-885 (moveOnWindows)
  - src-tauri/crates/gamelib-launch/src/move_install.rs (move_on_windows progress observer, copied as recorded)
severity: minor
platform: windows
ready: live-gate
---

## Problem

Recorded by the 91-09 move golden, copied by 91-16 (D-15). Windows move progress sends `bytes: ""` and `eta: ""` with every robocopy chunk. Robocopy run with `/NJH /NJS /NDL` prints a percentage and a file name, never the bytes moved or a time left, so the move dialog has a percentage and a file name and nothing else. The TS did the same and said so in a comment in the TS. The Rust port keeps it for parity, and its comment in the progress observer names this todo.

## Solution

Not part of the port. Two possible fixes: sum the source tree's size before the move and derive the bytes moved from the percentage, or parse robocopy's own byte columns. Update the move goldens in the same step, then check on the Windows machine with a real move (Phase 99).

## Resolution 2026-12-10

Fixed in fd61e77bd0 (91.2-20, D-48 D): the source tree's size is summed before robocopy starts (blocking pool, inside the op's awaited future, capped at 2,000,000 entries, no symlinks followed) and each progress message carries bytes (the total times robocopy's percent, in rsync's unit) and an ETA from the rate so far; delta key move-windows-robocopy-progress-has-bytes-and-eta. Robocopy's percent is per file, so the live Windows move (Phase 99, D-44) is what shows how the derived figure reads on a game with many files.
