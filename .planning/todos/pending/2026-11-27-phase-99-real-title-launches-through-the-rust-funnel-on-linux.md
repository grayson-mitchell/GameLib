---
created: 2026-11-27T00:00:00.000Z
title: 'Real-title checks left over on Linux: a native title GameLib starts itself, gamescope, MangoHud and GameMode'
area: launch
severity: medium
platform: linux
ready: human
found_by: 'Phase 88.3 plan 88.3-21 (D-16): Linux is proven by three-OS CI with a stub game; real-title launches are handed to Phase 99.'
files:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/game/readopt.rs
  - src-tauri/crates/gamelib-launch/src/builders
---

## Problem

88.3 closed Linux with CI and a stub game only. Phase 99 ran most of the checks live (99-20 Sitting L, 2026-12-25). The list is
in `## Phase 99 handoff (88.3)` of `.planning/phases/88-launch-pipeline/88-VALIDATION.md`.

## What passed, and is closed

- Play, status and Stop with a real title, ADOM: 99-UAT #67. It is a Steam game, so it started through `steam://`.
- A Windows game under GE-Proton: new prefix, start, re-adoption after GameLib was force-ended, play time: 99-UAT #71.
- A start through `umu-run`: 99-UAT #73.

## What is open

1. A real **native** title that GameLib starts itself (not Steam): the quit question, play time, the after-exit script, and
   re-adoption after a force end. 99-UAT #68, #69 and #70 passed with `xclock` as a sideloaded stand-in, not with a title.
   Needs: an installed native Linux game from GOG or a sideloaded one.
2. A game inside `gamescope` (99-UAT #72, not run): needs gamescope installed.
3. MangoHud and GameMode applied (99-UAT #74, not run): needs `mangohud` and `gamemoderun` installed.
