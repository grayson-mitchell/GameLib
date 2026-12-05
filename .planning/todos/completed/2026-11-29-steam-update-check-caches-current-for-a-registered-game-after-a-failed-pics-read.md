---
created: 2026-11-29T18:00:00.000Z
title: "A registered game with no prior state and a failed PICS read is cached as current with no reason"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/updates.rs
found_by: '89-06 recorded it (`updates--registered-pics-failure-no-prior-acf-current`); 89-21 filed it.'
---

## Problem

With no prior knowledge and a PICS read that failed, `decide` returns `current` with no `reason`, so the badge reads "up to date" although nothing confirmed it.

## Copied, not fixed (D-20)

`updates::decide` is ported branch for branch, so it returns the same.

## Fix

Return `unknown` (with a reason) when PICS failed and no prior state exists. Update the golden.

## Resolution (2026-12-03)

Fixed in quick 261203-qaq (RED `a5ccd7d21`, fix `84e9cf57e`). In `decide`, a failed PICS read (`pics-failed` or
`pics-timeout`) with no prior state is now `unknown` with the failure's reason for a Steam-registered game, as it already was
for a bridge game. A registered game with a prior state still keeps it, reaches its known target, or fixes its build, as
before. A registered game with Steam running (PICS not asked) or whose PICS answer left the branch unresolved is still
`current` from its ACF; neither is a failed read.

The golden case already existed (`updates--registered-pics-failure-no-prior-acf-current`, recorded in 89-06), and the oracle
was deleted in 89-19, so it was not recorded again. It is now a named delta in `golden/updates/deltas.json`: the replay
applies a stated rule (R) to every case and expects that case's result and `cacheAfter` entry as `unknown`/`pics-failed`.
The replay fails if a named case stops differing from its recording, and if an unnamed one differs.

Evidence (Windows, `gamelib-steamlib` with `-j 2`). Before the fix: the new unit test
`registered_with_no_prior_and_a_failed_pics_read_is_unknown_with_the_reason` failed (left `Current`, right `Unknown`), and the
golden replay failed on that case's decided state. After: `updates::` unit tests 24 passed, `golden_updates` 2 passed with
`compared 45 floor 45`; at the end of the quick task the whole crate passed, 166 tests, 0 failed.

Owed, not run: a live update pass on any OS with a Steam-registered game, Steam closed, and PICS unreachable.
