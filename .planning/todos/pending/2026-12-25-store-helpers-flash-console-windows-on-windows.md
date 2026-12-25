---
created: 2026-12-25
title: Every store helper run flashes a console window on Windows (legendary, gogdl, nile, comet)
area: runners
severity: medium
platform: windows
ready: live-gate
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

## Third draft (2026-12-25)

Still seen on the third 0.16.0 draft (`d89a33d213`) on Windows; the operator expected it fixed there. Decided with the operator the same day:
0.16.0 ships with it as a known issue and it is fixed in 0.16.1 (it is not new in 0.16.0). The log shows every gogdl run as
`powershell -NoProfile Start-Process '"gogdl.exe"' -Wait -NoNewWindow ...`: a PowerShell host started without a hidden window may be what
opens the console, so check that wrapper as well as `hide_window` in gamelib-proc's spec.

## Fixed in code (quick 261225-wfx, `6192a4da2e`)

Helper runs and the system probes start without a console window; the PowerShell host that runs a helper gets the flag, and its
`-NoNewWindow` makes the helper share that hidden console (read from the code, not seen on Windows yet). A game launch keeps its console. Still owed on Windows: a start, a Refresh and opening a library show no console window.
