---
created: 2026-11-28T00:00:00.000Z
title: 'A cancelled RunningPoll task finishes its in-flight probe after stop() and emits from the reset state'
area: steam
severity: minor
platform: any
ready: code
found_by: 'Phase 80 re-review (80-REVIEW.md IN-03), carried by Phase 89 D-09'
files:
  - src-tauri/crates/gamelib-steampoll/src/running.rs
---

## Problem

80-REVIEW.md IN-03: `tokio::select!` races only the branch futures. Once `ticks.tick()` wins, `poll.poll_once().await`
runs to completion even if the token is cancelled meanwhile (running.rs:210-213, 283 at review time; the select is now at
:265-267 and the misleading comment at :340). A `stop()` during a probe is followed by `transition(current)` against
`last_known = 0`, which emits `playing` for the running game after the stop and sets `last_known` again.

Phase 89 D-10/D-11 do not make this impossible: they move the library state and event handling to Rust but leave the
running poll task as it is (89-RESEARCH D-09), so it stays open.

## Fix

In the tick arm, `select!` the probe against `token.cancelled()`, or check `token.is_cancelled()` (or the generation)
before applying `transition`. Correct the comment at :340.
