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
