---
created: 2026-11-29T12:00:00.000Z
title: "Steam enrichOnce creates a library entry for an app the library does not hold"
area: steam-library
severity: minor
platform: any
ready: blocked
files:
  - src/backend/storeManagers/steam/gameMetadata.ts
  - src-tauri/crates/gamelib-steamlib/src/refresh.rs
---

## Problem

For an app that is not in the library, `enrichOnce` still does `library.set(appId, game)` and pushes the entry, so an
enrichment creates an entry from the caller's copy. Only a Refresh is meant to add an owned game.

Found by golden/enrichment `enrichment--absent-entry` (89-04).

## Not copied (D-10)

`Owner::apply_enrichment` (89-08) never fabricates an entry: an absent appId changes nothing and pushes nothing.
`golden/enrichment/deltas.json` names the case as a delta.

## Fix

Blocked on Phase 90, which ports `enrichOnce` onto `apply_enrichment`. Recheck then.

## Resolution (2026-12-03)

Already fixed by `155ca8d11` (89-17), before Phase 90. `enrichOnce` no longer calls `library.set` or pushes: it hands the
game to `steamlibApplyEnrichment`, and `Owner::apply_enrichment` edits through `edit_existing`, which changes and pushes
nothing for an appId the owner does not hold. `enrichOnce` is the only caller of `steamcm_store_enrich`, and no
`library.set(` call is left in the Steam store manager.

Checked 2026-12-03: `golden_refresh_apply` (3 passed, replays `enrichment--absent-entry`), `field_groups` (5 passed) and
`gameMetadata.rust.test.ts` (13 passed). Not checked in the running app.
