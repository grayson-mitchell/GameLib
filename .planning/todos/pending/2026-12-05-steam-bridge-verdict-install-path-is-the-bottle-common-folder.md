---
created: 2026-12-05T12:00:00.000Z
title: "Steam direct-launch bridge hand-off carries the bottle's steamapps/common, not the game folder"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs (BridgeHandoff)
  - src/backend/storeManagers/steam/bridge/directLaunchBridge.ts (97)
severity: minor
platform: any
ready: code
---

## Problem

The bridge verdict's `installPath` is the bottle's `steamapps/common`, not the game's own folder. The Rust hand-off keeps it (ruling 6, D-18); the bridge arm that reads it is TS until 97.

Source: 90.2-03 quirk 12; case `dl--bridge-install-handoff`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Pass the game folder when 97 ports the bridge arm, and re-record the case.
