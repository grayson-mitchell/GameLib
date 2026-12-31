---
created: 2026-11-27T00:00:00.000Z
title: 'Phase 99 on Linux: gamescope is still not proven'
area: launch
severity: medium
platform: linux
ready: live-gate
found_by: 'Phase 88.3 plan 88.3-21 (D-16): Linux is proven by three-OS CI with a stub game; real-title launches are handed to Phase 99.'
files:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/game/readopt.rs
  - src-tauri/crates/gamelib-launch/src/builders
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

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

- A real native title that GameLib starts itself (2026-12-27, installed 0.16.1): Endless Sky from GOG, Linux version.
  - The quit question named the game; Esc kept both open.
  - Force-end: only `gamelib-shell` was killed (SIGKILL by PID), the game ran on, and the next start logged
    `launch re-adoption: 1 adopted` and showed Playing without a click.
  - Play time went from 211 to 216 minutes for a run from 12:22:25 to 12:27:03, the forced end included.
  - The after-exit script ran when the game closed, in a second launch (12:28:22).
- GameMode (half of item 74), in that same session: `gamemoded -s<pid>` named the start script and the game's AppImage as registered,
  and GameMode was inactive again after the game closed.
- The MangoHud overlay (the other half of item 74), in a local AppImage of `e373264be9`: shown over a 64-bit DirectX 11 game under Proton.
  See `completed/2026-12-27-mangohud-on-stops-every-game-on-ubuntu-22-04.md` for the games it cannot show over here.

## Still open

gamescope (item 72). Not installed, and the machine's package sources do not offer it.

Handoff items 2 and 3 are about Windows and belong to the Windows todo.

## Fix

Run item 72 on a Linux machine that has gamescope and record the result in `99-UAT.md` or here.
