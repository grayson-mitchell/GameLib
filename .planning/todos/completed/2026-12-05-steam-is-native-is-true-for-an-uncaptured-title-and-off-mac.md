---
created: 2026-12-05T12:00:00.000Z
title: "Steam isNative answers true for a title whose platforms were never captured, and off Mac"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (is_native)
  - src/backend/storeManagers/steam/router/memberReads.ts (isNativeFromMirror, the parity twin)
severity: minor
platform: any
ready: human
status: "CLOSED 2026-12-05. Ruling: failing toward native is intended (a wrong bottle route for a Mac-native game is worse); launch captures platforms first, and off-Mac native is correct. Nothing to change."
---

## Problem

`is_native` fails toward native: an uncaptured title and every title off Mac read native. Off Mac that is arguably right; for an uncaptured Mac title it hides a Windows-only game until the capture lands. The Rust copy and the TS mirror read (Pitfall 6 twin) both keep it (D-18).

Source: 90.2-01 quirk 6; cases `route--is-native-uncaptured` and `route--is-native-off-mac`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide whether an uncaptured title should read unknown rather than native. If it changes, change both copies together (their parity test holds them equal) and re-record the two cases.
