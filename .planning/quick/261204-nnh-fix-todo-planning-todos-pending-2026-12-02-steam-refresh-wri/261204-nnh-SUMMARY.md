---
phase: quick-261204-nnh
plan: 01
status: complete
subsystem: steam
tags: [steam, refresh, steam_metadata, golden, delta]
requires: []
provides:
  - "Run::apply_result order: library apply, then steam_metadata compare-and-set, then after-refresh reconcile"
  - "golden/refresh/deltas.json with the refused-apply delta and its guard test"
affects: [gamelib-steamsvc]
tech-stack:
  added: []
  patterns: ["golden delta by rule (<family>/deltas.json + guard test), as redeem/client_setup"]
key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json
    - .planning/todos/completed/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
  deleted:
    - .planning/todos/pending/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md
decisions:
  - "Library apply first, metadata second (not a rollback): the compare-and-set makes the second order safe"
  - "Metadata stays before the after-refresh reconcile, which reads it via is_bridge_authoritative"
  - "Recording not edited; refresh--apply-throws-sync-failed replayed as a documented delta derived by rule"
metrics:
  duration: ~35m
  completed: 2026-12-04
actuals:
  tokens: 6000
  tasks: 2
  commits: 2
plan_head_before: 41e948df6ba53f3567f6ccdb0e5d9b685671bf2f
plan_head_after: f4137900a87817e34df8ce6794efbc46c555283c
---

# Quick 261204-nnh: Steam Refresh writes steam_metadata after the library apply Summary

A Steam Refresh now applies the library through the owner first, then its `steam_metadata` updates under the
compare-and-set, then the after-refresh reconcile, so a refused apply leaves `steam_metadata` unchanged. The one recording
of the old order is replayed as a documented delta derived by rule.

## Tasks

| Task | Name | Commit | Files |
| ---- | ---- | ------ | ----- |
| 1 | Refused apply leaves steam_metadata unchanged (tracer, TDD) | `492bc9084` | refresh.rs, golden_refresh.rs, refresh/deltas.json |
| 2 | Close the todo with a Resolution | `f4137900a` | todo pending -> completed |

## Evidence

- Step 0 (HEAD `41e948df6`): `gamelib-steamsvc` 171 passed / 0 failed (`golden_refresh` 7 passed); clippy 1.99.1
  `--all-targets` 0 warnings; retired `steamSvcRefresh.oracle.test.ts` 3/3.
- RED (tests + delta, old order): `golden_refresh` 7 passed, 2 failed, as planned:
  - `refresh_replays_what_the_typescript_recorded`: `refresh--apply-throws-sync-failed step 0: the metadata file was
    {"10":{...,"metacritic_score":70},...}, expected {"10":{... no metacritic_score ...},...}`
  - `a_refresh_writes_steam_metadata_after_the_library_apply_and_before_the_reconcile`: "the library apply runs before
    the Refresh writes steam_metadata" (app 10 already held `metacritic_score: 88` at the apply call).
  - The guard test passed at RED.
- GREEN: `golden_refresh` 9 passed / 0 failed; crate 173 passed / 0 failed (step 0 + 2); clippy 0; oracle 3/3;
  `cargo fmt -p gamelib-steamsvc --check` clean; the awk order check prints `lib meta rec `; `rustRefresh.ts` absent and
  unimported; the only fixtures path in this quick's commits is `refresh/deltas.json`; `pnpm -s planning-gates` 12/12.
- Prettier: no check, by design. The two Rust files have no prettier parser (`cargo fmt` is their formatter) and
  `deltas.json` plus `.planning/` are prettier-ignored (measured in the plan, 2026-12-04).

## Deviations from Plan

None - plan executed exactly as written. (The first attempt to commit Task 2 named the already-`git mv`-staged pending
path to `git add`, which git refused; the commit was re-run adding only the completed path, and it holds exactly the
two paths.)

## graphify

`graphify update .` exited 0 (rebuilt 49368 nodes, 139472 edges, 1314 communities). No tracked file under
`graphify-out/` changed, so nothing was committed there.

## Residual / owed

- Accepted: a process death between the library write and the metadata write leaves the metadata cache older than the
  library until the next Refresh (the reverse of the old window).
- Owed: no live check; the production owner's `apply_refresh` never refuses.
- `2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame` stays open, unchanged by this order.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json
- FOUND: .planning/todos/completed/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md
- FOUND commits: 492bc9084, f4137900a
