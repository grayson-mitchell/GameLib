---
created: 2026-11-29T18:00:00.000Z
title: "A confirmed-absent uninstall for an app with no library entry shows a Game Uninstalled notification with an empty title"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src/backend/storeManagers/steam/library/uninstallPolling.ts
found_by: '89-04 recorded it (`write_sites--poll-uninstall-native-no-entry`); 89-21 filed it.'
---

## Problem

With every root confirmed absent and no library entry, the tick still sends `gameStatusUpdate` `done` and the uninstalled toast, with an empty title. (The surviving-copy variant is `2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md`.)

## Copied, not fixed (D-20)

`Owner::uninstall_observe` takes the full-uninstall effects for an absent entry, as the golden records.

## Fix

Send no toast when the owner holds no entry (the status can still go out). Record a golden case first.
