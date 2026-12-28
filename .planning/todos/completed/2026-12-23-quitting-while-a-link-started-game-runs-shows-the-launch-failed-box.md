---
created: 2026-12-23T00:00:00Z
title: Quitting GameLib while a link-started game runs shows the "could not start" box
area: app-shell
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-app/src/links.rs
resolved: 2026-12-29
resolution: "Quick 261229-c3g. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

Phase 98.5 live gate: quitting GameLib while a game it started from a `gamelib://launch` link is still running shows, for a
moment, the native box that says the game could not be started, although the game ran fine.

Evidence, from the archived log of launch 5 in session `gamelib-gate-20261222T175950Z`, at 07:23:28 (only these fixed lines; the
lines around them carry a store account name and are not quoted here):

- `exit requested (code=Some(0))`
- `launch failed runner=gog: launch_run:shutdown`
- `link (OS deep link): A link launch failed, showing the error box`
- `exit finished in 490 ms`

## Cause

`launch_installed` in `src-tauri/crates/gamelib-app/src/links.rs` counts every `Err` from the launch as a failed launch: `failed`
is true for any `Err(_)`, so a launch that ended because GameLib is closing (`launch_run:shutdown`) shows `LAUNCH_FAILED` like a
launch that never started.

## Fix direction

Do not show the box for a launch that the shutdown ended: treat the shutdown error as "not a failure" at the `failed` check (or
return it as a distinct outcome), keep the box for every other error, and add a case beside the existing `show_launch_failed`
tests.

It is cosmetic (the game ran and GameLib was already quitting) and was kept out of the 98.5 gap closure.
