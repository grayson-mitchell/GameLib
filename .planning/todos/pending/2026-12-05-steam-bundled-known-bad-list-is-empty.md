---
created: 2026-12-05T12:00:00.000Z
title: "Steam bridge allowlist ships an empty knownBad list, so only CEG known-bad verdicts are reachable"
area: steam
files:
  - src/backend/storeManagers/steam/bridge/bridge-allowlist.json
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs (the bundled allowlist read)
severity: minor
platform: any
ready: human
---

## Problem

The bundled `knownBad` list in `bridge-allowlist.json` is empty, so the bundled non-DRM known-bad reasons cannot be reached and the route's known-bad rows are exercised only through CEG. The Rust route reads the same file (D-18).

Source: 90.2-01 quirk 10; every recorded known-bad route case is the CEG one. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Decide whether the bundled list should carry entries (or the row be retired). If entries are added, record golden cases for a bundled non-DRM known-bad verdict.
