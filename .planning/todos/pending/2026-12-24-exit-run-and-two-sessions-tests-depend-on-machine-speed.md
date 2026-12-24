---
created: 2026-12-24
title: Two gamelib-proc exit tests and one depot test depend on machine speed
area: testing
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-proc/tests/exit_run.rs
  - src-tauri/crates/gamelib-depot/tests/fetch.rs
---

## Problem

The same weakness as the tests fixed in batch 261224-fj8: they prove an order of events by how long it took.

- `exit_run.rs`, `exit_helpers_run_concurrently`: three 0.4 s helpers must finish within 1000 ms. Not seen failing.
- `exit_run.rs`, `an_overrunning_exit_helper_is_ended_with_its_group_inside_the_bound`: a 400 ms bound must be over within
  650 ms. Not seen failing.
- `gamelib-depot` `fetch.rs`, `cancel_during_an_outage_wait_returns_promptly`: a cancel must be answered within 100 ms. Not seen
  failing.

## Solution

Prove the order by events, as `quit_wineserver` now does (261224-fjb): helpers that wait for each other's start marker, and the same
overrun under two different bounds. No longer bounds and no retries.

The `two_sessions` test that was listed here is fixed: `2ef310ab9a` (99-26).
