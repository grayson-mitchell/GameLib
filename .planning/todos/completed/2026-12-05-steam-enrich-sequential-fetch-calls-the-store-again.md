---
created: 2026-12-05T12:00:00.000Z
title: "Steam metadata enrich has no already-captured check: a second sequential fetch calls the store again"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs (fetch_metadata_if_needed)
severity: minor
platform: any
ready: code
---

## Problem

A second, sequential fetch calls the store again with the entry as `cached`; only `ensurePlatformsCaptured` returns early. A wasted store call per re-render. The Rust keeps it (D-18).

Source: 90.2-04 quirk 15; case `enrich--fetch-sequential-same-appid-fetches-twice`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Return early when the entry is fresh, and re-record the case.

## Resolution 2026-12-08: fixed in 90.4-04

`Enricher::fetch_metadata_if_needed` now answers `Fetch::Fresh` when `entry_is_fresh(current, metadata)` holds: the entry is delisted, or it has cover art and the depot signal is captured. The check sits after the Joined and Refused tests and before the syncing-on emit, the insert, the registrant and the slot, so a complete entry makes no store call and flips no syncing indicator. `fetch_word` answers `settled` for it (no new wire word; `parseEnrichAnswer` is strict). The renderer path already gated on the same test in `memberReads.ts`, so this is a second line for any other caller. Case `enrich--fetch-sequential-same-appid-fetches-twice`: step 2 now records no store call, no apply and no syncing frames; the delta line is in `enrich/deltas.json`.
