---
created: 2026-12-28
title: "On macOS the running check of Steam Update, Verify and Move can miss the game when two Steam games run"
area: steam
severity: minor
platform: macos
ready: code
files:
  - src-tauri/crates/gamelib-steampoll/src/running_scan.rs
---

## Problem

The process scan answers one app id, the lowest. With two Steam games running, a check for the other one reads "not running". Quick
261228-ue7 closes this for the uninstall by an optional `appId` on `steampoll_read_running_app_id`; Update, Verify and Move do not pass it.

## Solution

Pass the app id at those call sites too, with a test of two running games each.

## Closed 2026-12-30 (quick 261230-tdo)

Fixed in `a9f06f53c0`. Live check: `2026-12-30-live-checks-of-batch-261230-tdo.md`.
