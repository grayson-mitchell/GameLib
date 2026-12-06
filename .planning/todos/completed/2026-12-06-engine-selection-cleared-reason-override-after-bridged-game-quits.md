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
status: "NO CHANGE 2026-12-06. Intended. The cleared selection is the in-memory, per-launch registry record (bottles/registry.rs:1-5), dropped by end_engine_launch on launcher exit (launch/step.rs:1062). reason=override is the removed record's own label (log_label, registry.rs:61): the launch used the stored pinned: override (decision/launch.rs:256). The stored per-game pin is untouched. gamelib.log pairs it: 20:14:54 uses ... reason=override, 20:17:09 selection cleared (was ... reason=override)."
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
