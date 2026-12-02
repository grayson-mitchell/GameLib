---
created: 2026-12-02T06:55:00.000Z
title: "Steam Refresh: a Mac Steam attempt that falls back to CM emits syncing twice and builds the inputs twice"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs (Run::try_mac, Run::sync_cm)
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/refresh--mac-steam-fallback-timeout.json
severity: minor
platform: macos
ready: live-gate
---

## Problem

`try_mac` emits `steamSyncStatus` `syncing` and builds the Refresh inputs (two ACF scans, a metadata snapshot, the
owner's library) before it asks Mac Steam for the owned set. When Mac Steam is unavailable the run falls back to CM:
`sync_cm` emits `syncing` again and builds the inputs again. The goldens pin both repeats
(`refresh--mac-steam-fallback-*`, emits `syncing, syncing, idle`).

## Why it is parked

The second `syncing` is the same state the renderer already shows, and the second input read costs milliseconds
against a Refresh that waits on the network. Reusing the first inputs would also reuse a metadata snapshot that is
older by the time of the CM logon.

## If it ever matters

Emit `syncing` once per Refresh and build the inputs once per source, or only when the first attempt was a Mac Steam
one that read no owned set. The 90.2 live gate's Mac items would show the single `syncing`.
