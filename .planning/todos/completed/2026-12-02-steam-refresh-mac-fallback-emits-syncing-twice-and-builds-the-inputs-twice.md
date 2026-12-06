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

## Resolution (2026-12-06)

Fixed in quick 261206-kqw: `783a780e1` (replay rule and deltas, RED), `d0c951242` (one `syncing`), `40b055f4d` (the
input-read pin, RED) and `ab8a8e9ab` (one input read).

A Steam Refresh now emits `steamSyncStatus` `syncing` at most once. A Mac Steam attempt that falls back to CM and then
syncs emits `syncing, idle`, where it emitted `syncing, syncing, idle`. The fallback reuses the inputs the Mac attempt
read (the ACF scans, the `steam_metadata` snapshot, the owner's library), and reads them afresh only when the Mac
attempt's own read failed. The CM arguments are unchanged: all 12 recorded two-call fallback cases sent byte-identical
inputs to both calls.

The staleness concern does not hold for the current code. The snapshot feeds only the CM arguments and the
compare-and-set, which skips every entry a concurrent writer changed, so an older snapshot lets a writer win more often
and never overwrites newer data. The owner's merge never writes an install, resume or mac_arch key onto an entry it
holds. Reuse ages the inputs by one Mac attempt (the helper is bounded at 30 s) plus the logon, against a CM call that
already ages them by up to 150 s.

The goldens were not re-recorded, because the TypeScript oracle is retired. The 13 cases whose emits change are
`refresh/deltas.json` entries, and the replay derives each expectation from the recording by one rule,
`single_syncing_emits`, with a guard test proving the rule changes exactly those 13 cases. The replay also pins the
number of input reads in every case.

Owed, not run: no live check. The 90.2 live gate's Mac items, if run, would show a single `syncing`.
