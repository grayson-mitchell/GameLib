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

## Resolution (2026-12-24)

Fixed in `714212caa6` and `ca5cc25528` (quick 261224-fjc). The likely cause above was right: a 250 ms stall reproduces the
failure exactly. The tests use a 600 s quiet window and move the tokio clock past it. `errors_before_any_success_still_demote...` and
`outage_exhaustion_reports_the_real_attempt_count` had the same weakness and were fixed too. All three pass under the stall and in
100 loaded runs.
