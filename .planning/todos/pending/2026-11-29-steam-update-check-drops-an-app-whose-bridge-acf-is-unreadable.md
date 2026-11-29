---
created: 2026-11-29T18:00:00.000Z
title: "An update check that cannot read a bridge app's ACF drops the app instead of reporting it unknown"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/updateDetection.ts
  - src-tauri/crates/gamelib-steamlib/src/updates.rs
found_by: '89-06 recorded it (`updates--bridge-acf-unreadable-no-candidate`); 89-21 filed it.'
---

## Problem

`classify` documents that an unreadable bridge ACF "is reported as unknown by the caller", but the caller drops the app: no result, no cache entry, and a prior entry stays as it was with its old `checkedAt`.

## Copied, not fixed (D-20)

The owner receives no observation for the app (the TS sends none), so the cache is unchanged, as the golden records.

## Fix

Send an `unknown` observation for the app, or drop the claim from the comment. Record a golden case first.
