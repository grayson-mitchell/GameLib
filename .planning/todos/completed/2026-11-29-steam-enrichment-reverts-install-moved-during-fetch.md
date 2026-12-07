---
created: 2026-11-29T12:00:00.000Z
title: "Steam enrichOnce writes a game built before the fetch over the live entry and reverts an install that landed meanwhile"
area: steam-library
severity: medium
platform: any
ready: blocked
files:
  - src/backend/storeManagers/steam/gameMetadata.ts
  - src-tauri/crates/gamelib-steamlib/src/refresh.rs
---

## Problem

`steamcm_store_enrich` is handed the library entry read before the fetch and returns a whole `game` built from it.
`enrichOnce` then does `library.set(appId, game)` and pushes it. An install, uninstall or install start that landed during
the fetch is overwritten with the old install fields, and the revert is pushed to the renderer (RESEARCH Pitfall 3). The
Refresh path patches the same shape with `overlayLiveInstallState`; enrichment has no overlay.

Found by golden/enrichment `enrichment--install-moved-during-fetch` (89-04): the entry after the fetch is
`is_installed: false` although the install landed first.

## Not copied (D-10)

`Owner::apply_enrichment` (89-08) merges only the owner_meta keys into the entry the owner holds now, so the Rust side
cannot revert install state. `golden/enrichment/deltas.json` names the case as a delta, with a reference built from the
live entry.

## Fix

Blocked on Phase 90: it ports `enrichOnce` onto `apply_enrichment`, which closes the TS bug. Until then the TS path still
has it. Recheck when `enrichOnce` stops calling `library.set`.

## Resolution (2026-12-03)

Already fixed by `155ca8d11` (89-17), before Phase 90. `enrichOnce` no longer calls `library.set` or pushes: it hands the
game to `steamlibApplyEnrichment`, and `Owner::apply_enrichment` merges only the owner_meta keys into the entry the owner
holds now. `is_installed` and `install` are not owner_meta keys, so an install, uninstall or install start that landed
during the fetch is kept.

Checked 2026-12-03: `golden_refresh_apply` (3 passed, replays `enrichment--install-moved-during-fetch`), `field_groups`
(5 passed) and `gameMetadata.rust.test.ts` (13 passed). Not checked in the running app.
