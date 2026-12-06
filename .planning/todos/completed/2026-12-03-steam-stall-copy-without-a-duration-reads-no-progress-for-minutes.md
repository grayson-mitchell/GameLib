---
created: 2026-12-03T09:57:00.000Z
title: "Steam install error: a stall marker with no msSinceProgress words the copy with an empty minute count"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/errors.rs (classify_depot_error, the stall branch)
  - src/backend/storeManagers/steam/depotErrors.ts (classifyDepotError: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

The stall branch computes `Math.max(1, Math.round(msSinceProgress / 60000))`. A marker that carries `isStall: true`
but no `msSinceProgress` gives `NaN`, which the TS passes to `t` as `count` (written `null` in the recording). The
copy then reads "No download progress for  minutes" with no number. `rustFailureToError` (and its Rust port) defaults
the field to 0, so only a TS producer of the marker (the DownloadManager watchdog) could hit this, and that one always
sets it.

Recorded by the 90.1-06 oracle (`errors--classify-stalled-without-duration`) and copied as recorded by 90.1-11 (D-18).

## If it ever matters

Treat a missing duration as one minute (the `max(1, ...)` floor) and change the golden in a separate, recorded step.

## Resolution 2026-12-07

Fixed in 90.3-06 (todo 20). A stall marker with no `msSinceProgress` now counts one minute (the `max(1, ..)` floor) instead of NaN, so the singular copy reads "No download progress for 1 minute". `errors--classify-stalled-without-duration` is re-recorded (`count: 1`) with a `deltas.json` line.
