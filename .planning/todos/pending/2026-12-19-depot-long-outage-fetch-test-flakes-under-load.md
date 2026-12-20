---
created: 2026-12-19
title: Depot fetch test a_long_outage_after_fetching_began_demotes_no_host flakes under load
area: steam
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-depot/tests/fetch.rs
---

## Problem

Failed once on macOS in the CI multi-crate `cargo test` step run locally (`left: 0, right: 1` at
`fetch.rs:600`), then passed 8 of 8 runs of `-p gamelib-depot --test fetch` alone.

The likely cause, not proven: under load the first fetch takes longer than the test's 200 ms outage
quiet window, so its error is already treated as an outage and no attempt is recorded.

## Done when

The test no longer depends on the first fetch finishing within 200 ms.
