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

## Resolution 2026-12-08: closed in 90.4-04, no code

Unreachable in production: `ops.rs` `decode` answers `steamlaunch_play:bad-args` through `valid_app_id` (a u32 test) before `play()` runs, so a non-numeric app id never reaches the auth note or the known-fix seed. The case `route--launch-non-numeric-app` drives the test-local `launch` composition in `tests/golden_route.rs`, which calls those two directly.
