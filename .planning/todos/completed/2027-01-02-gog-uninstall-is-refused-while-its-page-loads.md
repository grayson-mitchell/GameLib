---
created: 2027-01-02
title: "GOG: an uninstall right after opening the game's page may be refused"
area: gog
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-gog/src/library/install_info.rs
  - src-tauri/crates/gamelib-gog/src/game/uninstall.rs
---

## Problem

Read from the code during quick 270102-hxn, not seen in the app. `gogdl info`, which the game page runs, has the bare app name
as its abort id (`install_info_for`). Install, update, repair, import, move and uninstall claim that id, so one started while
the details are read is refused as already running. Amazon had the same fault.

## Solution

As in 270102-hxn: an id of its own for the read, a test with a held read, and a check that a read which outlives an uninstall
caches nothing of the installed game.

## Done 2027-01-02 (`47b6600306`)

Quick 270102-sl3: the page's read has an id of its own. Live check I13 in `LIVE-CHECKS.md` is owed.
