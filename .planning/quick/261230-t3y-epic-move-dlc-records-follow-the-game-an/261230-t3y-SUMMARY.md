---
phase: quick-261230-t3y
plan: 01
subsystem: gamelib-legendary (install move)
tags: [epic, legendary, move, dlc]
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/move_install.rs
    - src-tauri/crates/gamelib-legendary/src/library.rs
    - src-tauri/crates/gamelib-legendary/src/game/move_install.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_move.rs
decisions:
  - "A DLC that legendary could not record is logged and does not undo the move"
  - "Tests instead of a new golden file: the goldens are recordings of the TS, which had this bug"
requirements: [QUICK-261230-t3y]
completed: 2026-12-30
status: complete
commits: 1
---

# Quick 261230-t3y: an Epic title's DLC follows it in a move Summary

After a move, the old folder of an Epic title with an installed DLC is deleted, and the DLC's record names the new folder.

- **Old folder:** its delete no longer reads the title's own DLC records as another game's install (`removal_request`). Any
  other record there still refuses.
- **DLC record:** once legendary has recorded the title, `legendary move <dlc> <folder> --skip-move` runs for each DLC that was
  recorded in the same folder. This also covers a path the user sets by hand (`legendary_change_install_path`).
- **A failure:** a DLC that legendary could not record is logged and keeps its old path; the move is still done. When the
  title itself could not be recorded, no DLC is touched and the files go back as before.

## Checked

- The bundled legendary, over a synthetic config: moving the title left the DLC's record on the old path; the same command
  for the DLC rewrote it.
- All tests of gamelib-launch and gamelib-legendary, clippy and rustfmt pass (macOS). One test moves real files with a DLC
  recorded there. With the delete change taken out, that test and the DLC record test fail.

## Not checked

A move in the app of a real Epic title with a DLC, on any system. It is part of
`2026-12-11-live-check-move-over-a-folder-holding-another-stores-install.md`.
