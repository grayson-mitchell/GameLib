---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch watch on posix ends at once and sends nothing when the game is already running at Play"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs (the posix first tick)
severity: medium
platform: any
ready: code
---

## Problem

When the game is already running at Play, the watch ends at its first tick and never tracks it, so the card never shows playing and Stop's watch cancel finds nothing. The Rust keeps it (D-18).

Source: 90.2-02 quirk 10; case `watch--posix-already-running-at-play`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Track an already-running game (send `playing` and follow it to exit), and re-record the case.
