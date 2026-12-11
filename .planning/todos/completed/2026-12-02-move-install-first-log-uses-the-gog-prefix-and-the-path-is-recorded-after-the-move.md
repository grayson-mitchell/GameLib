---
created: 2026-12-02T05:10:00.000Z
title: "moveInstall logs its first line under the GOG prefix, and records the new install path with legendary even when the files did not all move"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:353-377 (moveInstall)
  - src-tauri/crates/gamelib-legendary/src/game/move_install.rs (move_install, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/move--mac--skip-move-failing-is-logged-and-the-move-is-done.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 91-09 move golden, copied by 91-16 (D-15). Two rough edges of `LegendaryGame.moveInstall`:

- The first line, `Moving <title> to <folder>`, is logged under the `Gog` prefix (the method was copied from the GOG manager), so a Legendary move shows up in the GOG log filter and not in the Legendary one. The Rust op writes `Moving <title> to <path>` under `Gog` as the golden records.
- On Windows the move answers done whatever robocopy did (see the inverted exit code todo), and then `changeGameInstallPath` runs `legendary move <app> <folder> --skip-move` after the files moved. If that call fails (the golden case: legendary exits 1) the failure is only logged as `Failed to set install path for <app>`, the library already holds the new path, and the answer is still done, so the renderer cannot tell that legendary's own record still names the old folder.

## Solution

Not part of the port. Log the first line under `Legendary`, answer an `error` status when legendary's `move --skip-move` fails (or run it before the files move and undo it on failure), and update the goldens and the replay in the same step.

## Resolution 2026-12-11

Fixed in d25973e5df and e53ccf2f2e (91.2-23, D-48 D). The first line is logged under the Legendary prefix (delta key legendary-move-logs-under-legendary). When `legendary move --skip-move` fails after the files moved, Rust moves them back through the same mover, puts the library and installed record back on the old path, logs the failure and answers `error`; if the move back fails too the answer names both folders (delta key legendary-move-undoes-when-the-record-fails). `change_install_path` answers as before for its other callers; `change_install_path_checked` hands the failure back. The replay rewrites the two `skip-move-failing` cases and derives the move back from the forward move; the goldens are not edited.
