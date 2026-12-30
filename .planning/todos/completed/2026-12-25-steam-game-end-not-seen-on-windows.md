---
created: 2026-12-25
title: 'FIXED, ready to close: on Windows GameLib did not see a Steam game end (passed live, in 0.16.1)'
area: steam
severity: minor
platform: windows
ready: human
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

## Fixed (quick 261225-wfx, `4b7ab7cb39`)

Windows keeps an exited process readable, start time included, while any program holds a handle to it, so the watch took the ended
game for a running one. It now asks first whether the process is alive.

## Passed live

2026-12-25, development build of `main` (`200a891347`) on Windows: All Will Fall, quit from inside, went back to Play and its play
time was recorded (recorded in `19812cb5e2`). The fix is in 0.16.1.

Nothing is left to do on it. It stays in `pending/` because 99-23 keeps every todo that a `todo:` line of `99-UAT.md` names
(#33, #43) there; the operator can move it to `completed/`.

## Closed 2026-12-31

Moved to `completed/` on the operator's word.
