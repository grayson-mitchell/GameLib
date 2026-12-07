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
