---
created: 2026-12-04T15:31:00.000Z
title: "Steam registered update reads the running game before it checks the appId"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/update_native.rs (update_registered_game)
severity: minor
platform: any
ready: code
---

## Problem

`update_registered_game` calls `steampoll_read_running_app_id` first and only then refuses a non-numeric appId
(`Invalid Steam appId <id>`). An invalid id costs a poll-crate round trip before the refusal, and the running
comparison runs against an id that can never match a running game.

The TypeScript `updateRegisteredSteamGame` did the same (`update_native--invalid-app-id`, recorded by the 90.1-07
oracle). 90.1-17 copied it (D-18).

## Fix

Check the appId (`is_numeric_app_id`) before the running read. Re-record `update_native--invalid-app-id` so its `rust`
list is empty, and the replay pins the order.
