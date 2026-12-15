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

## Resolution

Fixed in 96.3-18 (2026-12-12), with the Rust half landed in 96.3-06. `getSteamBottleSettings` in `src/backend/storeManagers/steam/bottle.ts` is a pure read: the CrossOver correction it composes is not written back to the row, and `isBottleReady` (which wrote `provisioned` on read) is deleted with its last caller. The Rust `bottled::facts::settings` (96.3-06) composes the same settings with no write and hands the correction back in `Composed::corrected_wine`, which the bottled Play persists once, at launch. The `bottled_facts` golden was re-recorded from the pure twin; `bottled_facts/deltas.json` is `{}` and the Rust replay meets every vector with no delta.
