---
created: 2026-12-05T12:00:00.000Z
title: "Steam metadata enrich capture wait is checked at 100 ms granularity against the 15 s bound"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/enrich.rs (ensure_platforms_captured)
severity: minor
platform: any
ready: human
status: "CLOSED 2026-12-05. Ruling: the inclusive boundary is intended; nothing to change."
---

## Problem

A fetch landing at 14 999 or 15 000 ms is captured on the tick that reaches 15 000; one at 15 001 ms is not, though it still writes and applies when it lands. Same boundary as route quirk 11. The Rust keeps it (D-18).

Source: 90.2-04 quirk 18; case `enrich--capture-in-flight-lands-15001-bound-hit` (and `-14999`, `-15000`). Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Nothing is broken. Decide whether the boundary is the intended one; if not, move it in Rust and re-record the boundary cases. If it is, close this todo with that ruling.
