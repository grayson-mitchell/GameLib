---
created: 2026-12-25
title: On Windows GameLib never sees a Steam game end, so it stays on Playing and records no play time
area: steam
severity: major
platform: windows
ready: live-gate
files:
  - src-tauri/crates/gamelib-steamlaunch/src/prod.rs
---

## Problem

99-20 Sitting W, items 33 and 43, on 0.16.0. Both Steam games were found running within seconds of Play, but after the game was
quit from inside it GameLib stayed on Playing until Stop was pressed:

- Total War: PHARAOH DYNASTIES (2951630, own launcher): `running: pids [30324, 35036]` at 09:05:49, nothing more. At 09:09 no
  process was left under the game folder and Steam's `RunningAppID` was 0.
- ADOM (333300, no launcher): `running: pids [35500]` at 10:01:48, nothing more until the user's Stop
  (`ending Playing state … (no-process)`).

No play time was recorded for the ADOM session; the page kept the account's earlier total.

## Next

The watch finds the game but its end check does not fire on Windows. Check what `watch.rs` polls after `running:` on Windows
(the pid set, `RunningAppID`, the folder) and why neither the pids going away nor `RunningAppID` 0 ends it. Test on Windows
with a one-process game first.

## Fixed in code (quick 261225-wfx, `4b7ab7cb39`)

Windows keeps an exited process readable, start time included, while any program holds a handle to it, so the watch took the ended game for a
running one. It now asks first whether the process is alive. Still owed on Windows: a game quit from inside goes back to Play and its play time
is recorded.
