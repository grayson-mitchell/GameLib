---
created: 2026-12-17
title: redist::tests::no_crossover_install_skips_the_kill_but_still_reaps fails intermittently
area: testing
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steambridge/src/redist
---

## Problem

`cargo test -p gamelib-steambridge --lib` failed once on this Mac on 2026-12-17 in
`redist::tests::no_crossover_install_skips_the_kill_but_still_reaps`, then passed alone on the next run with no
change. Timing-dependent, like the other intermittent steambridge tests.

## Solution

Find the race (probably a reap waited on by time, not by event) and make the test wait on the event. Loop the test
(`for i in $(seq 50)`) before and after.
