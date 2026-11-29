---
created: 2026-11-29T18:00:00.000Z
title: "Clearing forcedWindowsViaBottle writes steam_metadata only, so the library entry and the renderer keep the stale forced-Windows state"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steamlib/src/metadata.rs
found_by: '89-01 recorded it (`forcedWindowsViaBottleCleared-*`); 89-21 filed it.'
---

## Problem

`forcedWindowsViaBottleCleared` and a confirmed-absent bottle or bridge uninstall tick clear the flag in `steam_metadata` and touch nothing else: the library entry, `steam_library.json` and the renderer are not updated or pushed, so a stale forced-Windows state can stay visible until the next Refresh.

## Copied, not fixed (D-20)

`Owner::clear_forced_windows` sets the sub-key to `false` through `set_metadata_subkey` and pushes nothing, as the golden records.

## Fix

Push the entry after the clear (and persist, if the flag is mirrored into it). Record a golden case first.
