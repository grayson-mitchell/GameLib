---
created: 2026-12-02T06:55:00.000Z
title: "Steam Refresh: the bridge launch-target backfill now runs after the apply and the idle emit, so a bridge title missing its target shows one Refresh later"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs (refresh: returns bridgeAppIds, runs no backfill)
  - src/backend/storeManagers/steam/library/rustRefresh.ts (syncOwnedLibraryRust: the TS original, backfill before the apply)
  - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs (BACKFILL_DELTA)
severity: minor
platform: macos
ready: live-gate
---

## Problem

The TypeScript Refresh repaired missing bridge launch targets (`backfillBridgeLaunchTargets`) on the lease it held,
between the CM call and the library apply, so the repaired `steam_metadata` entry and the Refresh's own update landed
in one pass. The Rust Refresh (90-13) leaves the backfill to the TS shim (90-18, P-03): it answers
`{exec, bridgeAppIds}` and the shim runs the backfill after the apply and after the `idle` emit, on an open-session
lease.

Two consequences, both recorded as a delta in `golden/refresh--bridge-bottle-backfill`'s replay:

- A bridge title that is missing its launch target shows it one Refresh later, not in the Refresh that found it
  missing. A launch in between still resolves the target at launch time (`resolveBridgeLaunchExe`), so nothing breaks.
- The old order had a flaw the new one removes: the backfill's write made the Refresh's own metadata update for that
  app stale-skipped (the golden records `metacritic_score` lost). Now the update applies and the backfill writes
  after it.

## Why it is parked

Bridge titles are a Mac-only, allowlisted set, and the launch path covers the gap. The 90.2 live gate's Mac items
observe the changed timing.

## If it ever matters

Run the backfill inside the Rust Refresh on the lease it holds, between the CM call and the apply, once the Rust side
has a PICS port for it (the TS one reads `steamcm_product_info`).

## RESOLVED 2026-12-08 (95-11)

Folded into the port: the Rust Refresh now runs the bridge launch-target backfill itself, on the CM path, on the lease it already holds, AFTER the library and `steam_metadata` apply and BEFORE the terminal `idle` frame, through the `gamelib_steamsvc::ports::BridgeBackfill` port that the shell implements over `gamelib_steambridge::launch_exe::backfill_launch_targets`. The target lands in the same Refresh, the Refresh's own metadata update for that app is applied (not stale-skipped), and the backfilled `.bridge.launchTarget` survives beside it. `golden_refresh` asserts both, and `refresh/deltas.json` records the delta from the TypeScript recording. The TS Refresh shim is one `steamsvc_refresh` call and `bridgeAppIds` is gone from both sides; `backfillBridgeLaunchTargets` is deleted from `launchTarget.ts`. The Mac Steam path (no lease) still runs no backfill; a missing target there is resolved at launch.
