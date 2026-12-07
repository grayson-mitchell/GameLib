---
created: 2026-12-05T12:00:00.000Z
title: "Steam metadata enrich flips the syncing indicator on and off when the store answers nothing"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs (the syncing emit)
severity: minor
platform: any
ready: code
---

## Problem

noData, an error and a rejection all flip the indicator on and off; six concurrent fetches flip it once. A brief spinner for nothing. The Rust keeps it (D-18).

Source: 90.2-04 quirk 19; cases `enrich--fetch-no-data-writes-nothing`, `enrich--fetch-store-error-settles`, `enrich--fetch-invoke-rejects-releases-slot`, `enrich--fetch-six-appids-sixth-waits-for-slot`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Raise the indicator only when a fetch will write; re-record the cases.
