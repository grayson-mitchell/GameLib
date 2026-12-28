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

## Solution

Remove them only when the uninstall poll sees the game gone.
