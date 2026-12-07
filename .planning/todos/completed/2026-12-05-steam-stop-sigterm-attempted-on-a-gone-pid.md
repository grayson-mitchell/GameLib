---
created: 2026-12-05T12:00:00.000Z
title: "Steam Stop attempts SIGTERM on a pid that is already gone"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
  - src-tauri/crates/gamelib-proc/src/kill_tree.rs (terminate_stamped_pids)
severity: minor
platform: any
ready: code
---

## Problem

The TS put the attempt in `kills` and it threw ESRCH. 90.2-11 changed its shape: the Rust still attempts it (the scan stamped the pid), but the stamped kill declines it as `Gone`, so no signal reaches a reused pid. The recorded outcome is kept (D-18).

Source: 90.2-03 quirk 4; cases `stop--posix-gone-between-scan-and-signal`, `stop--posix-all-gone-before-signal-no-process`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Drop a pid whose stamp no longer matches before the attempt, so `kills` lists only real signals; re-record the two cases.

## Resolution 2026-12-08: closed in 90.4-04, no code

Kept: `stop_inner` records a pid as termed only on `Signalled::Sent` (stop.rs, the SIGTERM loop), and the stamped signal checks each target first (`gamelib-proc/src/kill_tree.rs`: `Gone` and `NotOurs` are declined), so no signal reaches a gone or reused pid. A pre-check would add a probe and a TOCTOU window to save nothing.
