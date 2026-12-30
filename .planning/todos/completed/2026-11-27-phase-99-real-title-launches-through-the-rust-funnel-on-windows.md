---
created: 2026-11-27T00:00:00.000Z
title: 'Windows: a launcher-style game GameLib starts itself keeps the run open until the whole game ends (A7)'
area: launch
severity: medium
platform: windows
ready: human
found_by: 'Phase 88.3 plan 88.3-21 (D-16): Windows is proven by three-OS CI with a stub game; real-title launches are handed to Phase 99.'
files:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-proc/src/adopt.rs
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

88.3 closed Windows with CI and a stub game only. Phase 99 ran the checks live (99-20 Sitting W, 2026-12-25).

## What passed, and is closed

- Play, quit, play time and the after-exit script with Balrum (GOG): 99-UAT #30 and #31. On the first start the game page was
  replaced by "Cannot get game info" (99-UAT #29), kept by
  `2026-12-25-game-page-replaced-by-cannot-get-game-info-while-a-game-runs.md`.
- Re-adoption after GameLib was force-ended, with play time and the after-exit script: 99-UAT #32.

## What is open

PowerShell `Start-Process -Wait` waiting for a game's descendants (assumption A7, item 3 of `## Phase 99 handoff (88.3)` in
`.planning/phases/88-launch-pipeline/88-VALIDATION.md`): the run stays open until the whole tree has ended.

99-UAT #33 did not prove this. It used a Steam game, which the Steam client starts, not GameLib's `Start-Process`. Needs: a
GOG, Epic or sideloaded game on Windows whose first program opens a second one and exits.

**2026-12-31, quick 261231-dze:** A7 holds with a stub game through the real powershell.exe (`stub_game.rs`,
`the_powershell_form_keeps_the_run_open_until_a_handed_off_child_ends`): the first program had exited, its child was running, and
PowerShell and the run both stayed open until the child ended. The test fails without `-Wait`. What is left is one look with a
real title started from the game page: Playing must stay after the launcher closes and go back to Play when the game is closed.

## Closed 2026-12-31

Closed by the operator on the stub-game test. No real launcher-style title was run through GameLib's own `Start-Process`; that
look is waived, not passed.
