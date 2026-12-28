---
created: 2026-11-29T12:00:00.000Z
title: "A Steam Refresh drops an entry absent from its result and leaves the app's steam_metadata entry behind"
area: steam-library
severity: minor
platform: any
ready: blocked
files:
  - src/backend/storeManagers/steam/library/rustRefresh.ts
  - src-tauri/crates/gamelib-steamlib/src/refresh.rs
resolved: 2026-12-29
resolution: "Quick 261229-c3h. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

`applyRustRefreshResult` does `library.clear()` and sets only the games the result lists, so an app Steam no longer
reports leaves the library and `steam_library.json`, while its `steam_metadata` entry stays. A later Refresh that lists
the app again seeds its art and verdicts from that stale metadata. The renderer is not told the entry went either: the TS
pushes only the entries that remain.

Found by golden/refresh_apply `refresh_apply--entry-removed` (89-04). Recorded for a not-installed entry; an installed one
is dropped the same way.

## Copied, not fixed (D-20)

`Owner::apply_refresh` (89-08) removes the entry and pushes only the entries that remain, as the TS does. It returns the
removed appIds in `RefreshReply::removed`, so the shell can tell the renderer and clear the metadata once Phase 90 moves
`steam_metadata` writes next to the apply.

## Fix

Phase 90 owns the `steam_metadata` writes. Use `removed` there to drop the metadata entry and to push the removal.
