---
created: 2026-12-05T12:00:00.000Z
title: "Steam route verdict accepts an appId past u32 and still routes and asks for its Mac arch"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (bridge_route_verdict, the numeric appId check)
severity: minor
platform: any
ready: code
---

## Problem

`NUMERIC_APP_ID = /^\d+$/` passes `4294967296`. A Windows-only metadata entry for it routes `bridge` / `pending-scan`, and even an unknown overflow id sends a `steamlib_mac_arch` call. Steam appIds are u32. The Rust route port keeps the TS check (D-18).

Source: 90.2-01 quirk 1; cases `route--bridge-route-u32-overflow-*`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Refuse a digit string that does not fit a u32 before any read, as the Play op already does for its launch URL (T-90.2-38). Re-record the `route--bridge-route-u32-overflow-*` cases.
