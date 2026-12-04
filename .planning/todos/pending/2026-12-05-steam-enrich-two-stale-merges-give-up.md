---
created: 2026-12-05T12:00:00.000Z
title: "Steam metadata enrich gives up after two stale merges and leaves the Refresh's entry"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs (the stale re-run)
severity: minor
platform: any
ready: human
---

## Problem

The second attempt sends the library entry as `current` and the refreshed entry as `cached`, then gives up; the enrich result is lost until the next fetch. The Rust keeps it (D-18).

Source: 90.2-04 quirk 17; case `enrich--fetch-stale-twice-gives-up`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide whether a bounded third attempt or a later retry is wanted; change and re-record the case.
