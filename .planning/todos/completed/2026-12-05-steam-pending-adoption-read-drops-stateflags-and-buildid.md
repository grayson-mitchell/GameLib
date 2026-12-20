---
created: 2026-12-05T12:00:00.000Z
title: "Steam pending-adoption baseline stores stateFlags and buildid but every read drops them"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (the record parse and the D-10 ACF fallback)
severity: minor
platform: any
ready: code
---

## Problem

`parsePendingAdoption` kept only `mtimeMs` and `content`, so the D-10 ACF fallback compares the content and mtime against the current ACF and never the stored `stateFlags` / `buildid`. The Rust parse keeps that (D-18).

Source: 90.2-04 quirk 8; no single case (the stored shape is in every `adoption--install-tail-*records*` case). Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Read the stored `stateFlags` and `buildid` and use them in the fallback comparison; add a golden case.

## Resolution 2026-12-21: fixed in 90.5-05

`PendingRecord::parse` now requires and keeps the baseline's `stateFlags` and `buildid` (and `rustReadFailed`), so a resumed record is not thinned; a record without them is malformed and cleared on read (D-05, no migration). `is_steam_adopted_acf` reads an ACF whose text, stateFlags and buildid equal the baseline's and only its mtime moved as a touch, not adoption. New case `adoption--status-mtime-only-touch-not-adopted` pins it (a play-gate case: the status op never reads the ACF).
