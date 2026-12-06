---
created: 2026-12-05T12:00:00.000Z
title: "Steam Play consults the Mac Steam adoption gate on Windows and Linux"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (play_gate)
severity: minor
platform: any
ready: code
status: "MERGED 2026-12-06 into 2026-12-05-steam-adoption-gate-consulted-on-linux-launch.md (same fix: gate the adoption check on macOS in the Play op)."
---

## Problem

The full Play path consults the adoption gate off macOS (route quirk 8 extended). The Rust keeps it (D-18). Fix it together with `2026-12-05-steam-adoption-gate-consulted-on-linux-launch.md`.

Source: 90.2-02 quirk 4; cases `launch--windows-native-launch-dialog`, `launch--linux-native-rungameid`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Gate the adoption check on macOS in the Play op and re-record the two cases.
