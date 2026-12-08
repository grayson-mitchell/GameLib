---
created: 2026-12-03T16:18:47.000Z
title: "Steam shared-redist abort before the appinfo read leaves every declared depot in no list"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/redist.rs (download_leased)
severity: minor
platform: any
ready: code
---

## Problem

`downloadSharedRedistDepots` promises that every declared depot lands in exactly one of `depots`, `failed` or
`skipped`. An abort that lands before the game appinfo read breaks that promise. The plan-build retry throws
`DepotPlanAbortedError` out of the call, so no list holds any depot. The bottle runner catches the throw and does not
settle its ledger, so in practice the depots are retried. But the call breaks its own rule, and a caller that trusts
the rule would lose them.

The golden `redist--aborted-throws` (recorded by 90.1-08) pins this. 90.1-18 copied it in Rust (D-18): the op answers
the abort as an `Err(PlanError)`.

## Fix

Answer an abort as a result with every declared depot it already knows under `failed` (or as a distinct `aborted`
status), not as a throw. The game appinfo has not been read at that point, so "every declared depot" is empty. Decide
whether an `aborted` status is the clearer shape. Re-record the golden in the same change.

## Resolution

Closed by 95.1-04 (2026-12-09). An abort during the plan-build reads now answers a result with the new status
`aborted`, `depots` and `skipped` empty and `failed` every declared depot known at the abort (empty before the game's
appinfo read; all declared ones when the 228980 read is the one cut short), instead of throwing. A caller never
settles on `aborted`; the bridge runner maps it to `cancelled`. Recorded as a delta on `redist--aborted-throws` in
`redist/deltas.json`, derived from the recording by the replay.
