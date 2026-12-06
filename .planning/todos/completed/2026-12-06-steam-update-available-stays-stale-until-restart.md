---
created: 2026-12-05T19:20:00.000Z
title: "Steam 'update available' stays after the ACF says the game is current, until GameLib restarts"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/update_info.rs
severity: medium
platform: any
ready: code
resolved: 90.2-39 live gate on signed v0.15.1, 2026-12-06: item 2 passed (restored ACF cleared update available after Refresh, no restart)
---

## Problem

Found by the 90.2-29 live gate on the signed v0.15.0 (item 2 of `90.2-HUMAN-UAT.md`, gap G-90.2-2-STALE).

After the faked update on WazHack (264160), the ACF `buildid` was put back to 9044149 while GameLib was running (Steam
then rewrote `TargetBuildID` to 0). GameLib kept showing the Update button and "update available" until it was
restarted; after the restart it was gone. The update state is read once and not re-read when the ACF changes, and an
explicit Refresh did not clear it either (see also `2026-12-06-steam-refresh-does-not-refresh-the-visible-library.md`).

## Fix

Find where the update-available answer is cached (Rust owner state or the TS game info) and invalidate it when the
Steam poll sees the game's ACF change, and on an explicit Refresh. Pin it with a test that changes the ACF build and
expects the update state to clear without a restart.
