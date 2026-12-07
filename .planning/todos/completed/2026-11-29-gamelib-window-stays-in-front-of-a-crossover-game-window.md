---
created: 2026-11-29T07:40:00.000Z
title: "GameLib's window stays in front of the game window on a CrossOver launch"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/raise.rs
  - src/backend/storeManagers/storeManagerCommon/games.ts
severity: minor
platform: macos
ready: live-gate
found_by: "88.3-22 live run of 88-HUMAN-UAT on the signed v0.14.0 build, 2026-11-28 (R88F2); operator observation on Caravan SandWitch (Amazon via nile, CrossOver 26.3), not scored"
---

## Problem

When Caravan SandWitch is launched from Play on the CrossOver engine, GameLib's own window stays in front of the game's
window; the game does not come to the front on its own. The operator saw it on the CrossOver launches of the gate run
(launch 1; the Staging launch was on the same title and reported slow, which the operator attributes to Wine).

`88-HUMAN-UAT.md` withdraws the Wine window raiser from live scoring: its callers are the Steam bridge's bottle monitor
and the sideload launch, and Epic, GOG and Amazon launches (the P5 titles) do not call it (read at `703112588`, not
re-checked by a live run). That fits the observation, but the run did not prove the cause.

## Idea

Decide whether a runner-launched Windows title should get the raise the sideload launch gets (`raise_wine_window`, which
waits on the shutdown token and has a stop), then confirm live on a CrossOver title that the game window comes to the
front without stealing focus back from the user. Check first whether the stay-in-front is GameLib's window or the
CrossOver/Wine window ordering, since only the first is GameLib's to fix.
