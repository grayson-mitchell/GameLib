---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch watch on win32 with no install folder sends no status frame at all"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs (the win32 decide and finish)
severity: minor
platform: any
ready: code
---

## Problem

The case header says `[launching, done]`, but with the production wire the claim lands after the run has finished, so the late decision is dropped and the claim is released `false`: the renderer never sees the game start or end. The posix no-folder case does send `[launching, done]`. The Rust keeps it (D-18).

Source: 90.2-02 quirk 7; case `watch--win32-no-install-folder`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide `launching` before the folder resolve on win32 too (as posix does), or send `done` on finish when nothing was sent; re-record the case.
