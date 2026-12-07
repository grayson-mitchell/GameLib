---
created: 2026-12-05T12:00:00.000Z
title: "Steam Restart now with a pending record sends steam://exit to a Steam that is not running"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (restart)
severity: minor
platform: any
ready: code
---

## Problem

The record path never checks whether Steam runs before it quits it; the first probe at 500 ms finds it gone and relaunches. The no-record path's own comment says a URL sent to a stopped Steam launches it, so the `exit` may start Steam only to quit it. The Rust keeps it (D-18).

Source: 90.2-04 quirk 1; case `adoption--restart-steam-not-running-with-record`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Probe for a running Steam first and skip the quit when none runs; re-record the case.

## Resolution 2026-12-08

Fixed in 90.4-02. `run_restart_now` now probes whether Steam runs before anything else on the record path, the same order the no-record 1026-edge press uses: a stopped Steam goes to the new `start_steam_for_pending_record` (the same D-05 refusals first, then `steam-starting`, the relaunch, `done`, answer `relaunched`, record cleared); a running Steam takes the quit and wait as before; a probe that fails is said once (WARN, "could not tell whether Steam runs") and read as running.

Twelve restart goldens were hand-edited (a pre-probe spawn prepended to eleven; `adoption--restart-steam-not-running-with-record` lost its `steam://exit` spawn and its 500 ms wait, so `atMs` is 0), each with a 90.4-02 line in `adoption/deltas.json`. The not-running case lost the quit because a URL sent to a stopped Steam starts it, so the quit only started Steam to quit it and the 500 ms poll then found nothing to wait for.
