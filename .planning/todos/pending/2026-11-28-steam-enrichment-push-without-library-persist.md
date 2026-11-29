---
created: 2026-11-29T12:00:00.000Z
title: "Steam enrichment pushes the enriched entry to the renderer and persists no steam_library bytes"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/gameMetadata.ts
  - src-tauri/crates/gamelib-steamlib/src/refresh.rs
---

## Problem

`enrichOnce` (`gameMetadata.ts`) writes the metadata store, sets the library Map entry and sends `pushGameToLibrary`,
but it never writes `steam_library`. The enriched owner_meta keys reach `steam_library.json` only when something else
persists the Map (a poll, a Refresh). A quit before that loses them from the file, though the metadata store still holds
them.

Found by golden/enrichment (89-04): every enriched case records a `steam_metadata` write and no `steam_library` write,
and the file's sha256 equals the seed's.

## Copied, not fixed (D-20)

`Owner::apply_enrichment` (89-08) copies it: the entry is merged and pushed with `PersistClass::Skip`, so the golden
replays byte for byte. The entry is in the owner's memory, so the next change of any entry writes it.

## Fix

Persist enrichment on the coalescing schedule (`PersistClass::Coalesced`). That changes the bytes of
`golden/enrichment` for every enriched case, so it is a deliberate golden update with a delta naming it, not a quiet fix.
Phase 90 ports `enrichOnce` onto `apply_enrichment`; decide it there.
