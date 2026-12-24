---
created: 2026-12-25
title: A Steam uninstall from GameLib on Windows deletes the files itself, and the running Steam client keeps listing the game as installed until it restarts
area: steam
severity: medium
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs
---

## Problem

99-20 Sitting W, item 43, ADOM (333300) on 0.16.0:

```
SteamGame: Steam helper unavailable for appId 333300 (unsupported-platform); deleting in GameLib
SteamLibraryManager: removeSteamInstallCopy removed appId 333300 source 'native'
```

The files and the ACF were gone, but the open Steam client still showed ADOM as installed; the operator had to restart Steam.

## Fix

On Windows, either ask the running Steam client to uninstall (`steam://uninstall/<appid>`) or tell the user Steam shows it until
it restarts. Decide which; a silent mismatch between GameLib and Steam is the fault.
