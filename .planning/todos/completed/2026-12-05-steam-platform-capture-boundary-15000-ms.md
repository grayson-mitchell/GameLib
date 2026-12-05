---
created: 2026-12-05T12:00:00.000Z
title: "Steam platform-capture wait boundary: a fetch at exactly 15000 ms is captured, 15001 ms is not"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs (ensure_platforms_captured)
severity: minor
platform: any
ready: human
status: "CLOSED 2026-12-05. Ruling: the inclusive boundary is intended; nothing to change."
---

## Problem

The capture poll checks after the tick that reaches the 15 s deadline, so the bound is inclusive at 15000 ms and exclusive past it. Recorded as a fact; the Rust keeps the 100 ms tick against the 15 s Clock deadline (D-18).

Source: 90.2-01 quirk 11 (a fact, not a defect); 90.2-04 quirk 18 is the same boundary on the enrich path. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Nothing is broken. Decide whether the boundary is the intended one; if not, move it in Rust and re-record the boundary cases. If it is, close this todo with that ruling.
