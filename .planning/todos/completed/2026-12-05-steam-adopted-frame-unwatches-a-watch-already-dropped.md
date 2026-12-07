---
created: 2026-12-05T12:00:00.000Z
title: "Steam adoption: an adopted event unwatches a watch the poll crate already dropped"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (on_adoption_state)
severity: minor
platform: any
ready: code
---

## Problem

The adopted event sends `steampoll_adoption_unwatch` for a watch the poll crate dropped when it emitted. A redundant call. The Rust handler keeps it (D-18).

Source: 90.2-04 quirk 12; case `adoption--watch-frame-adopted-clears-record`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Skip the unwatch on an adopted event; re-record the case.


## Resolution 2026-12-08

Fixed in 90.4-01. `on_adoption_state` now calls the new `clear_and_push` (the INFO cause line, record clear, signed-in note dropped, one status push) and sends no `steampoll_adoption_unwatch`; `clear_and_unwatch` is unchanged for its other callers and now calls `clear_and_push` first. The poll crate removes its own entry, only for its own version, as it emits adopted, so the second removal was redundant and could drop a replacement watch. Case `adoption--watch-frame-adopted-clears-record` was re-recorded by hand (the unwatch element removed, the one status push kept) and the new `adoption/deltas.json` carries its line.
