---
created: 2026-12-05T12:00:00.000Z
title: "Steam Stop reports stopped when the grace runs out with an empty rescan, though the pid never exited"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs (the grace end)
severity: medium
platform: any
ready: code
---

## Problem

A grace that runs out with an empty rescan still reports `stopped` and sends `done`, even though the signalled pid never exited (the rescan missed it). The Rust keeps it (D-18).

Source: 90.2-03 quirk 1; case `stop--posix-grace-rescan-empty-no-kill`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Probe the signalled pids' stamps at the grace end rather than trusting the rescan, and report `failed` when one is alive; re-record the case.
