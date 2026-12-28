---
created: 2026-12-25
title: A Steam uninstall from GameLib on Windows and Linux deletes the files itself, and the running Steam client keeps listing the game as installed until it restarts
area: steam
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs
resolved: 2026-12-29
resolution: "Quick 261228-ue7. Live checks: 2026-12-29-live-checks-of-the-steam-uninstall-fixes.md"
---

## Operator decision (2026-12-27)

On Windows and Linux, hand the uninstall to the Steam client when it is running.

## Problem

99-20 Sitting W, item 43, ADOM (333300) on 0.16.0:

```
SteamGame: Steam helper unavailable for appId 333300 (unsupported-platform); deleting in GameLib
SteamLibraryManager: removeSteamInstallCopy removed appId 333300 source 'native'
```

The files and the ACF were gone, but the open Steam client still showed ADOM as installed; the operator had to restart Steam.

Linux is the same (99-20 Sitting L, item 79, Avernum 6, 206060, 0.16.0): the same two log lines, folder and ACF gone, and the open
Steam client still listed it. `compatdata/206060` and `shadercache/206060` were left behind.

## Fix

On Windows and Linux, either ask the running Steam client to uninstall (`steam://uninstall/<appid>`) or tell the user Steam shows it until
it restarts. Decide which; a silent mismatch between GameLib and Steam is the fault.
