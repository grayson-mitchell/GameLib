---
created: 2026-11-28T00:00:00.000Z
title: 'The install tick takes pending_outcome before the retarget guards, so an early return drops the outcome'
area: steam
severity: minor
platform: any
ready: code
found_by: 'Phase 80 re-review (80-REVIEW.md A-IN-04), carried by Phase 89 D-09'
files:
  - src-tauri/crates/gamelib-steampoll/src/install_loop.rs
---

## Problem

80-REVIEW.md lists A-IN-04 as "Not fixed": `pending_outcome.take()` still precedes the first retarget guard
(install_loop.rs:706-717 at review time; the `take()` is now in `tick` at :643, the source re-check at :653). If the
retarget guard returns early, the `SteamInstallAppOutcome` taken into the observation is never delivered and the next tick
starts without it.

## Fix

Take the outcome only after the guards pass, or put it back (`*pending_outcome = obs.install_app_outcome.take()`) on
every early return. Add a test that retargets the source between the snapshot and the apply and asserts the outcome is
still pending on the next tick.
