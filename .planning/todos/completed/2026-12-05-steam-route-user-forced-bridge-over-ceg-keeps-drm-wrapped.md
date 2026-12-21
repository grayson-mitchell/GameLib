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

## Resolution 2026-12-21: closed in 90.5-09, no code (D-03)

Decided 2026-12-21 (90.5 D-03): a user-forced bridge over a CEG title drops `knownBadReason: drm-wrapped`. Already met by
97-04 D-16: `route.rs` carries `knownBadReason` null on every row a user-forced bridge reaches, and row 4, which fires only
when the bridge was not forced, keeps `drm-wrapped`. The golden `route--row4-ceg-user-forced-bridge-falls-to-row6` is a
documented delta that names this todo (`route/deltas.json`).
