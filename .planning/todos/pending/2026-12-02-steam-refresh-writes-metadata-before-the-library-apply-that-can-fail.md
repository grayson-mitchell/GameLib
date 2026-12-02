---
created: 2026-12-02T06:55:00.000Z
title: "Steam Refresh: the steam_metadata updates are written before the library apply, so a failed apply leaves new metadata and an old library"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs (Run::apply_result)
  - src/backend/storeManagers/steam/library/rustRefresh.ts (applyRustRefreshResult: the TS original, same order)
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/refresh--apply-throws-sync-failed.json
severity: minor
platform: any
ready: code
---

## Problem

`apply_result` applies the `steam_metadata` entries first and the library through the owner second, copied from the
TypeScript (golden `refresh--apply-throws-sync-failed`). When the owner refuses the write the Refresh reports
`sync-failed` and the shim rethrows, but the metadata is already changed while the library is not.

## Why it is parked

The production owner's `apply_refresh` does not refuse (`OwnerPort` returns `Ok` for it), so the window needs a future
owner failure. A retry Refresh rewrites both, and the metadata entries are caches.

## If it ever matters

Apply the library first and the metadata after it, or roll the metadata back on a refused apply. The compare-and-set
`apply_metadata_updates` makes the second order safe.
