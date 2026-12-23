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

## Resolution (2026-12-24)

Fixed the evening it was filed, in `283ad60a0a`: the op single-flights by app id across the process, and this test shared its id with
another, so it could join that pass. It has its own id now. The `redist::` tests passed 60 of 60 runs, 12 processes at a time.
