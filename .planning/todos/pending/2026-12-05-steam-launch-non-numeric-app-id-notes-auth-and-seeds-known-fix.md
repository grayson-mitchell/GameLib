---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch on a non-numeric appId still notes the auth trigger and seeds the known fix"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (launch_route)
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs
severity: minor
platform: any
ready: code
---

## Problem

Before it returns false, a launch on a non-numeric appId notes the auth trigger and sends `steamlib_mac_arch seedKnownFix` for an id that cannot exist. The Rust port keeps the order (D-18).

Source: 90.2-01 quirk 7; case `route--launch-non-numeric-app`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Refuse a non-numeric appId first, before any side effect, and re-record the case.
