---
created: 2026-11-29T18:00:00.000Z
title: "Resolving a bottle root for an uninstall poll tick writes wineVersion to steam_store config"
area: steam-library
severity: minor
platform: any
ready: blocked
files:
  - src/backend/storeManagers/steam/library/installRoot.ts
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
found_by: '89-04 recorded it (every `write_sites--poll-uninstall-*` case that reads a bottle or bridge root); 89-21 filed it.'
---

## Problem

The TS root resolution (`getBottleSteamappsRoot`) writes `wineVersion` to `steam_store/config` as a side effect, so a read-only poll tick performs a store write.

## Copied, not fixed (D-20)

The owner takes its roots from the caller (`PollRoots`) and does not write it, but the TS caller still resolves the root, and still writes, until Phase 90 ports `installRoot.ts`.

## Fix

Move the resolution to a pure read in Phase 90 and drop the write, or write it where the bottle is provisioned.
