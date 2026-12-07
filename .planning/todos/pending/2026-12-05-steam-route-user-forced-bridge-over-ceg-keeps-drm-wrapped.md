---
created: 2026-12-05T12:00:00.000Z
title: "Steam route: a user-forced bridge over a CEG title keeps knownBadReason drm-wrapped with no notice"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (row 4 falling to row 6)
severity: minor
platform: any
ready: code
---

## Problem

With the user forcing the bridge over a CEG-wrapped title, the verdict carries `knownBadReason: "drm-wrapped"` while `noticeRequired` is `false`, so a stale reason rides an answer that shows nothing. The Rust port keeps it (D-18).

Source: 90.2-01 quirk 4; case `route--row4-ceg-user-forced-bridge-falls-to-row6`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide whether the reason should be dropped when the user forced the route, or the notice shown; change route.rs and re-record the case.
