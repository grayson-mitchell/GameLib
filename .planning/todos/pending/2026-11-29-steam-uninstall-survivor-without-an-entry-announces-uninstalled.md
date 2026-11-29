---
created: 2026-11-29T12:00:00.000Z
title: "An uninstall with a surviving copy and no library entry announces \"Game Uninstalled\""
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/library/uninstallPolling.ts
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
---

## Problem

`pollUninstallOnce` takes its copy-survives branch only when the library holds an entry (`survivorSource && survivor.installPath
&& existing`). With a surviving copy and no entry it falls through to the full-uninstall branch, which sends `gameStatusUpdate`
`done` and the `notify.uninstalled` toast with an empty title, although another copy is still installed.

No recorded golden has this shape (`write_sites--poll-uninstall-native-no-entry` has no survivor).

## Copied, not fixed (D-20)

`Owner::uninstall_observe` takes the same branches: an absent entry goes to the full-uninstall effects whatever the probe
found. The owner never fabricates an entry, so the entry-less case can only arise from a race with a Refresh.

## Fix

Send the copy-survives notice (with the survivor's label) whether or not the entry exists, and no uninstall toast. A golden
case for it must be recorded first, because none exists.
