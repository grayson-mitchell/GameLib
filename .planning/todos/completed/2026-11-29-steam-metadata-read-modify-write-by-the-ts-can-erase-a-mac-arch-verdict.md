---
created: 2026-11-29T18:00:00.000Z
title: "A TS read-modify-write of steam_metadata that read before a Mach-O verdict landed erases the verdict keys"
area: steam-library
severity: medium
platform: any
ready: blocked
files:
  - src/backend/storeManagers/steam/bridge/bridgeVerdict.ts
  - src-tauri/crates/gamelib-steamlib/src/metadata.rs
found_by: '89-06 recorded it (`mac_arch--ts-metadata-rmw-read-before-verdict-loses-verdict`); 89-21 filed it.'
---

## Problem

A TS `steamMetadataStore.set(appId, { ...existing, ... })` that read the entry before a verdict landed replaces the whole entry and erases `mac_arch`, `mac_arch_source` and `mac_arch_verified`, while the library entry (and its persisted copy) keeps `mac_arch`. The next Refresh rebuilds from the metadata and the badge reverts, and `macArchCheckNeeded` asks again.

## Copied, not fixed (D-20)

The owner's own writes are dot-path sub-key writes (D-06, `metadata.rs`), so they cannot cause it, but the TS writers (`bridgeVerdict.ts` and others) are whole-entry writes until the `steam_metadata` mirror is deleted in Phase 97 (D-28).

## Fix

Close it in Phase 97 by moving every `steam_metadata` writer to dot-path writes or to the owner.

## Resolution (2026-12-24)

No TypeScript writes `steam_metadata` any more; `src/backend` is gone. In Rust the owner writes sub-keys, and the enricher, which
does write a whole entry, compares and sets against the entry it read and merges again when that changed
(`gamelib-steamlaunch/src/enrich.rs`, `merge_and_write`), so a verdict that lands in between is kept.

A Steam Refresh also writes whole entries, from an earlier snapshot. `apply_metadata_updates`
(`gamelib-steamsvc/src/refresh_inputs.rs`) skips every entry that changed since that snapshot, pinned by `tests/refresh_inputs.rs`.
