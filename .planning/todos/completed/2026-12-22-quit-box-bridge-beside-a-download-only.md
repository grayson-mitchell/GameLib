---
created: 2026-12-22T00:00:00Z
title: The quit box when a bridge hosts a game beside a download only (no ordinary game) is not covered by the quit golden
area: quit
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-app/src/quit.rs
  - src-tauri/crates/gamelib-app/tests/fixtures/golden/quit/deltas.json
resolved: 2026-12-29
resolution: "Quick 261229-c3g. Live checks: 2026-12-29-live-checks-of-batch-261229-c3d.md"
---

## Problem

98.5-19 makes the quit box count a bridged game running beside an ordinary game (the gate's item 46). The quit golden pins that
case and the bridge-only case, but not the third combination: a bridged game running beside an active download and no ordinary
game. Which wording and which single box that combination shows is decided by the same form-reading code, but nothing asserts it.

## Fix direction

Add a golden case and a unit test for the combination, decide the wording with the operator if it reads wrongly, and cover it in
the next live quit re-check.

Source: noted while planning `98.5-19-PLAN.md`; deliberately left out of that plan (2026-12-22).
