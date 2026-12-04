---
created: 2026-12-05T12:00:00.000Z
title: "Steam Stop consults the tracked-run kill on every Stop past the delegated cancel"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs (the stop cascade)
severity: minor
platform: any
ready: code
---

## Problem

`killTracked` is consulted on every Stop that gets past the delegated cancel, before the bridge record and the monitor phase, even for a game GameLib did not spawn. The Rust cascade keeps the order (D-18).

Source: 90.2-03 quirk 6; the `stop--cascade-*` cases. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Consult the tracked-run kill only when the funnel holds a run for the app; re-record the cascade cases.
