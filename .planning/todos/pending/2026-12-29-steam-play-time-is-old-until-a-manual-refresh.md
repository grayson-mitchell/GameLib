---
created: 2026-12-29
title: "A Steam game's play time stays old after the game closes, until a manual Refresh"
area: steam
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
---

## Problem

Split out of `2026-12-25-scripts-card-shown-for-steam-games-but-scripts-never-run.md` when that was closed. Seen once, in 99-20 Sitting L
on 0.16.0 (Linux) with ADOM (333300): after the game closed, GameLib showed the old Steam play time, and the right one only after a manual
Refresh. Not looked into; other systems not checked.

## Solution

Find where the shown play time comes from, and read it again when the watch sees the game end.
