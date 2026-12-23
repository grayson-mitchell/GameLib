---
created: 2026-12-17
title: steambridge_quit_wineserver_runs_every_bottle_at_once fails intermittently
area: testing
severity: minor
platform: any
ready: code
files:
  - src-tauri/src/steambridge_dispatch.rs
---

## Problem

During the 92.3 close-out (plan 92.3-21, 2026-12-17), `cargo test --bin gamelib-shell` failed `steambridge_quit_wineserver_runs_every_bottle_at_once` in 1 of 4 runs. Phase 92.3 did not touch the steambridge quit path, so this is an existing timing sensitivity. The test asserts that every per-bottle `wineserver -k` runs concurrently. Under load, its timing window can probably be missed.

## Solution

Run the test in a loop under load to reproduce it. Then make the concurrency assertion structural rather than wall-clock based: for example, record start events and assert that every helper started before any of them finished, instead of comparing against a time bound. Do not loosen the bound.

## Resolution (2026-12-24)

Fixed in `eddbcea4e0` (quick 261224-fjb). Each stand-in now finishes only after it has seen the other one start, so the test
fails if the kills run one after the other. The bound test runs the same kill under a short and a long bound. Neither reads a clock.

The old failure did not reproduce (0 of 50 loaded runs), so the evidence is that no time limit is left to miss, plus three
mutations that each fail the right test.
