---
created: 2026-12-06T09:35:00.000Z
title: "Investigate: the pinned engine selection for a bridged game is cleared with reason=override right after the game quits"
area: steam
files:
  - src-tauri/src/engine_dispatch.rs
  - src-tauri/crates/gamelib-engine/src/lib.rs
severity: minor
platform: macos
ready: live-gate
found_by: "90.2-39 live gate item 3, observation 2026-12-06"
---

## Problem

When All Will Fall (2706020), launched from GameLib through the bridge, was quit at 20:17:09, `gamelib.log` showed
`[Shell] Engine: 2706020 selection cleared (was engine=pinned name="Wine-Staging 11.20 + DXVK-macOS 1.10.3 (built-in)"
... reason=override)`. It is not known whether clearing a pinned engine selection when a game exits is intended.
Whether the operator set the pin in that run was not checked. Out of scope for 90.2 (no item checks it).

## Fix

Read `engine_dispatch.rs` for what logs "selection cleared" and which path passes `reason=override` at game exit. If it
is a deliberate reset of a one-run override, document it and leave it; if it drops a pin the user set, fix it and add a
test. Reproduce with a bridged game launched from GameLib and then quit.
