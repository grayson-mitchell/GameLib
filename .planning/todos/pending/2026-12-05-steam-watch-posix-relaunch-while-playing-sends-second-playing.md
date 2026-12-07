---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch watch on posix sends a second playing frame on a relaunch while playing"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs (the relaunch reassert)
severity: minor
platform: any
ready: code
---

## Problem

A relaunch while the game is already playing re-sends `playing`. Harmless to the renderer today, but a duplicate frame. The Rust keeps it (D-18).

Source: 90.2-02 quirk 9; case `watch--posix-relaunch-while-playing-reasserts`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Suppress a `playing` that does not change the status, and re-record the case.
