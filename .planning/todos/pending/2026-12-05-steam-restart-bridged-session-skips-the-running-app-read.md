---
created: 2026-12-05T12:00:00.000Z
title: "Steam Restart now refuses a bridged session without reading Steam's running app"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (the restart refusal)
severity: minor
platform: any
ready: human
---

## Problem

A bridged session skips the Rust running-app read entirely, and the refusal is the same `adopt-restart-game-running` notice as for a Steam game. Ruling 5 made the bridged check fail closed first (90.2-13); the notice still does not say the game is a bridged one (D-18).

Source: 90.2-04 quirk 4; cases `adoption--restart-refused-bridged-*`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide whether the bridged refusal needs its own copy; if so, add a refusal kind and re-record the cases.
