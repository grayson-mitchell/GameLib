---
created: 2026-12-22T00:00:00Z
title: The first uninstall of a GameLib-installed native Steam game fails with DirectoryNotEmpty
area: steam
severity: minor
platform: macos
ready: live-gate
files:
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs
resolved: 2026-12-29
resolution: "Quick 261228-ue7. The cause was never found: the removal is tried once more after a second, and the log now names what was left. Live checks: 2026-12-29-live-checks-of-the-steam-uninstall-fixes.md"
---

## Problem

Phase 98.5 live gate, item 25, launch 5: uninstalling WazHack (264160, native Mac) at 08:06:00 showed an error message (operator).
The terminal has `remove_copy ... remove failed (DirectoryNotEmpty)`; a second try 12 seconds later removed it. The install folder
was not empty at the end of the delete. What added or kept a file there is not known.

## Fix direction

On the operator's Mac, list the folder's contents the moment the first delete fails (a late `.DS_Store`, a file Steam writes back,
or the game still exiting are the likeliest), then either retry the folder removal once after a short bounded wait or delete what
that process wrote. Do not retry blindly before the cause is on paper.

Source: the `test: 25` gap entry in `98.5-UAT.md`. Not named by the operator for fixing; recorded here so it is not lost
(2026-12-22).
