---
created: 2026-11-27T00:00:00.000Z
title: 'Phase 99 on Linux: a real native title from a store, gamescope, MangoHud and GameMode are still not run'
area: launch
severity: medium
platform: linux
ready: live-gate
found_by: 'Phase 88.3 plan 88.3-21 (D-16): Linux is proven by three-OS CI with a stub game; real-title launches are handed to Phase 99.'
files:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/game/readopt.rs
  - src-tauri/crates/gamelib-launch/src/builders
---

## Problem

88.3 proved the Linux launch path with CI and a stub game only. Its handoff (`## Phase 99 handoff (88.3)` in
`.planning/phases/88-launch-pipeline/88-VALIDATION.md`) asked for real launches. Most were run in Phase 99 (compared 2026-12-27 with
`99-UAT.md`); this todo keeps only what was not.

## Passed

- A real Windows title under Proton (Our Free World Demo, Epic): new prefix, start, re-adoption after GameLib was force-ended, play
  time (71); started through umu (73).
- Status events and Stop with a real title, ADOM (67). It is a Steam game, so Steam starts it and GameLib only watches it.
- The quit question and kill (68), play time and the after-exit script (69), and native re-adoption (70), each with a sideloaded
  stand-in (`xclock`, or ADOM's own program), not a real title.

## Still open

1. A real native Linux title that GameLib starts itself (GOG, Epic or sideloaded): Play, status, quit question, play time, after-exit
   script, and re-adoption after a force-end. The stand-ins of 68 to 70 took the same path, so a surprise is unlikely. The signed-in
   GOG library has native Linux games, Endless Sky among them.
2. MangoHud and GameMode (item 74). Neither is installed on the Linux machine; its package sources offer both.
3. gamescope (item 72). Not installed, and the machine's package sources do not offer it.

Handoff items 2 and 3 are about Windows and belong to the Windows todo.

## Fix

Run them on a Linux machine and record each result in `99-UAT.md` or here. Item 3 may stay open until a machine with gamescope is to hand.
