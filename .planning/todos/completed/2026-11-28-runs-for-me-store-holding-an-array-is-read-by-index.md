---
created: 2026-11-28T00:00:00.000Z
title: 'A hand-edited runs-for-me store holding an array is read by index and the indexes survive into the written record'
area: launch
severity: minor
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as a D-20 candidate by 88.3-01 or 88.3-02, ported as recorded by plan 88.3-05; cases: map-array-keeps-valid-items-by-index, record-darwin-array-store-value-is-read-by-index (golden runs_for_me)).'
files:
  - src/backend/launcher.ts
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
---

## Problem

`getRunsForMeMap` uses `Object.entries`, so a `games` value of `["auto"]` becomes `{"0": "auto"}`, and the next write keeps that key. Copied as recorded in `runs_for_me_map`.

## Fix

Treat anything but a plain object as empty.

## Resolution (quick 261128-r54, 2026-11-28)

**Cause.** `getRunsForMeMap` treated an array as an object, so `Object.entries` returned its valid string items under
their indexes; `runs_for_me_map` copied that with an explicit array arm. The indexes then reached the UI and, through
the whole-record write, the next written record (`{ '0': 'auto', Quail_legendary: 'auto' }`).

**Change.** Anything but a plain JSON object (an array, null, a number, a string) is an empty map, in
`getRunsForMeMap` (`Array.isArray` check) and in `runs_for_me_map` (the array arm is gone). A store holding
`["auto"]` now answers `{}`, and the next record writes `{ Quail_legendary: 'auto' }`. Values outside the three-state
set are still dropped.

**Golden.** The two array vectors were renamed in place, keeping their inputs: `map-array-keeps-valid-items-by-index`
to `map-array-is-empty` (output `{}`), and `record-darwin-array-store-value-is-read-by-index` to
`record-darwin-array-store-value-is-treated-as-empty` (write and push carry only `Quail_legendary`). MANIFEST stays
58/58. As in the sibling todo, the vectors file was changed by a scripted transform because the TS vectors suite skips
on Windows; a temporary unskipped copy of that suite passed over the committed file (67 passed), and ubuntu CI's
compare run stays the standing check against the real TS.

**Verified.** jest `runsForMe` 9 passed / 66 skipped to 10 passed / 67 skipped (the new TS test was red first: the map
answered `{ '0': 'auto' }`); the Rust unit test was renamed `the_map_drops_garbage_and_treats_an_array_as_empty` and
flipped (red first); `--test golden_runs_for_me` 3 to 4 (new `an_array_store_is_empty_and_no_index_key_is_written`);
`--lib funnel::playtime` 3, `--test funnel` 18 and `--test single_flight` 18 unchanged; clippy, `cargo fmt --check`,
scoped prettier and `pnpm codecheck` clean. Commit `b00e8c7b0`.
