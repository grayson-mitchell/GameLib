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
