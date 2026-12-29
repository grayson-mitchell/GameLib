---
created: 2026-12-28
title: "Steam uninstall with settings removal ticked erases the settings even when the user then cancels in Steam's window"
area: steam
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-app/src/uninstall.rs
---

## Problem

When GameLib's box was accepted with the removal of settings ticked and the uninstall is then handed to Steam, GameLib removes its
settings and logs of the game right after the hand-over. If the user presses Cancel in Steam's window, the game stays and its GameLib
settings are gone. Found by reading the code in quick 261228-ue7; rare, since the box is normally skipped when Steam does the uninstall.

The game's downloaded fix file goes the same way, with or without the tick, on every hand-over (review of 261228-ue7, WR-04). Since
261228-ue7 Windows and Linux users with "Delete Steam games directly in GameLib" on reach this too, whenever Steam runs.

## Solution

Remove the settings, the logs and the fix file only when the uninstall poll sees the game gone.

## Closed 2026-12-30 (quick 261230-tdo)

Fixed in `fbd4a1fe7e`. The pending removal is held in memory only, so a quit of GameLib before Steam is done keeps the settings. Live check: `2026-12-30-live-checks-of-batch-261230-tdo.md`.
