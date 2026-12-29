---
created: 2026-12-22T00:00:00Z
title: Two identical display-sleep assertions are held while a game runs
area: launch
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/src/app_shell_native.rs
  - src/frontend/state/sleepAssertion.ts
resolved: 2026-12-29
resolution: "Quick 261229-c3g. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

Phase 98.5 live gate, item 10, launch 3: `gamelib-shell` held two identical `PreventUserIdleDisplaySleep` assertions while Trash
Goblin ran. Both released on Stop. Two owners each take one: the launch funnel (`funnel/run.rs`, near lines 502 to 510) and the
renderer's sleep assertion (`state/sleepAssertion.ts`, reaching the shell through `app_shell_native.rs`, near lines 467 to 476).

## Fix direction

Give the assertion one owner. The funnel knows when a game starts and ends, so the renderer's request is the one to drop, unless
the renderer also guards a case the funnel does not (a game started outside the funnel); check that before deleting either.

Source: `.planning/phases/98.5-shell-cutover-sidecar-off-ts-deletion-and-live-gate/98.5-GATE-FINDINGS.md` and the `test: 10` gap
entry in `98.5-UAT.md`. Kept out of Phase 98.5's gap closure by the operator (2026-12-22).
