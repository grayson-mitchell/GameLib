---
created: 2026-12-06T15:30:00.000Z
title: "A bridged game's exe keeps running headless after its bottle's wineserver dies, so the session and Steam's playing claim last until the operator presses Stop"
area: steam-bridge
status: "RESOLVED 2026-12-06 in c8ae50810 (debug headless-exe-dead-wineserver). The bottle process monitor learns the session's wineserver pid once (engine_bottle_reap_survivors, new scope observe) and, after 4 consecutive ticks with that pid gone while a game process still matches, ends the session with one INFO line and a scope-all reap. Live gate passed the same day: server killed mid-game, session ended without Stop (the INFO line at 16:00:35, game stopped 16:00:36, reap 16:00:37, Mac Steam Remove 16:00:39), in-game quit, immediate replay and Stop mid-game all unaffected."
files:
  - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
  - src/backend/storeManagers/steam/bridgeBottleSettle.ts
  - src-tauri/crates/gamelib-engine/src/bottles/reap.rs
severity: medium
platform: macos
ready: live-gate
found_by: 'debug session orphan-winedevice-stale-claim (2026-12-06), live gate: forced variant, `pkill -9 -f bin/wineserver` mid-game.'
---

## Problem

The orphan-winedevice fix (a4348dad2) reaps a bridged game's bottle processes after a game exit is detected (6 s
idle-only settle) and after every `wineserver -k` GameLib issues. It does nothing while the game itself is still alive.

When the bottle's wineserver dies mid-session, the game exe does not exit. On 2026-12-06 (Gothic 1 Remake, 1297900,
`pkill -9 -f bin/wineserver` mid-game) the game exe (pid 37083) stayed in state R, and so did every other process of the
bottle (services, two winedevice, plugplay, svchost, explorer, rpcss, the G1R launcher, the bridge helper). No game exit
was detected, so the idle-only settle never ran, GameLib kept showing the game as running, and Mac Steam kept announcing
"playing Gothic 1 Remake" until the operator pressed Stop (which reaped all 10 processes and logged "Remove 1297900 from
running list" two seconds later).

The claim is therefore stale for as long as the headless exe survives, and a launch on another device disconnects the
Mac exactly as in the original incident (`RecvMsgClientLoggedOff('Logged In Elsewhere')`).

## Solution

Not designed. Leads, unverified:

- Detect a dead wineserver for a live bridged session (the bottle's `server-<dev>-<ino>` session dir has no live
  `wineserver` process, or the wineserver's pid is gone) while a game process is still matched, and then reap the bottle
  with scope `all`, bounded, through the existing `engine_bottle_reap_survivors` op. Decide whether to tell the user
  first: a game with no server cannot render or save, so ending it is likely right, but confirm it is never a false
  positive during the legitimate ~3 s probe/stop windows (see the relaunch debug sessions `gothic-remake-relaunch-after-qu`
  and `steam-drm-relaunch-same-boot` in `.planning/debug/knowledge-base.md`).
- Reuse the process monitor's tick rather than a new timer; per the sidecar exit contract anything new is `unref()`'d and
  leaves no in-flight work at boot.
- Live gate: repeat the forced variant (kill the bottle's wineserver mid-game) and expect the session to end and the
  Remove line to appear without pressing Stop.
