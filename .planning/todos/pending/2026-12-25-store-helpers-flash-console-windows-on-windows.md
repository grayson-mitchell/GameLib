---
created: 2026-12-25
title: Every store helper run flashes a console window on Windows (legendary, gogdl, nile, comet)
area: runners
severity: medium
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-proc/src/spec.rs
---

## Problem

Seen in 99-20 Sitting W (items 19 to 21), on 0.15.6 and still on 0.16.0. At each start, at each Refresh (one press opened
four), on opening a library and at other actions, a cascade of console windows opens in front of GameLib, stays a few seconds
and closes. The operator: "very ugly". One window per helper run: `legendary.exe`, `gogdl.exe`, `nile.exe`, `comet.exe`.

## Cause (from the code, not confirmed)

`gamelib-proc/src/spec.rs` already has `CREATE_NO_WINDOW`, applied only when a spec asks for `hide_window` (the TS
`windowsHide`, Pitfall 12). The runner specs evidently do not ask for it. The log's `Running command: powershell -NoProfile
Start-Process … -NoNewWindow` lines are the copy-paste form of the command, not how it is spawned.

## Fix

Set `hide_window` for every runner and helper spec on Windows (not for a game). Test on Windows: Refresh opens no window.
