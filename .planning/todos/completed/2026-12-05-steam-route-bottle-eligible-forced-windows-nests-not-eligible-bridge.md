---
created: 2026-12-05T12:00:00.000Z
title: "Steam route: bottle-eligible with forced Windows nests a not-eligible bridge verdict"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (the bottle-eligible answer and its nested bridgeRoute)
severity: minor
platform: any
ready: code
---

## Problem

With Windows forced, the answer is `eligible: true` with a nested `bridgeRoute` of `not-eligible`, because the nested verdict is computed without `windowsBuildChosen`. A reader of the nested verdict sees a contradiction. The Rust port keeps it (D-18).

Source: 90.2-01 quirk 5; case `route--bottle-eligible-forced-windows`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Compute the nested bridge verdict with the forced-Windows input, and re-record the case.

## Resolution 2026-12-21: closed in 90.5-09, no code (stale)

Already fixed by 97-04 D-10(c): `bottle_eligible` now passes `windows_build_chosen` into the nested bridge verdict
(`route.rs`), so a forced-Windows copy never nests a `not-eligible` bridge. The golden
`route--bottle-eligible-forced-windows` is a documented delta that names this todo (`route/deltas.json`).
