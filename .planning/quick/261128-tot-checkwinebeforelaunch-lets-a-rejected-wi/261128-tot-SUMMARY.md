---
phase: quick-261128-tot
plan: 01
subsystem: gamelib-launch
tags: [wine, check_wine, golden, rust]
status: complete
requires: []
provides:
  - "check_wine_before_launch treats a failed alternative-wine discovery as no wine found"
  - "golden/check_wine/deltas.json records discovery-rejection-is-no-wine-found"
affects:
  - src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
    - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/result.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/events.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/requests.json
  moved:
    - .planning/todos/completed/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md
decisions:
  - "A failed discovery counts as an empty list (download path runs), not as a failed check"
commits: 3
plan_head_before: 4bce14f54254ed911d23a739c0b939b2e19366cc
plan_head_after: 6bb732800
actuals:
  tasks: 2
  commits: 3
---

# Phase quick-261128-tot Plan 01: A rejected wine discovery is no wine found Summary

`check_wine_before_launch` now logs a failed alternative-wine discovery as one fixed-text backend line and goes on into the default-wine download, the same path an empty list takes. It no longer escapes the op as `launch_check_wine_before_launch:failed`.

## What changed

- `src/prepare/check_wine.rs`: the discovery call is a `match`. `Err(reason)` logs `Error when looking for an alternative wine version Error: {reason}` (category word only, not gated by `disable_logs`) and gives an empty list. The `FAILED` constant is gone, so the op's `Err` is only `bad-args`. Module and fn docs name the change and the delta. `download_default_wine` is unchanged.
- Golden case `check-alternatives-discovery-rejects`: `result.json` (now `ok: false` with the game's wine), `events.json` (seq 4 and 7 added) and `requests.json` (seq 5 and 6 added) were edited by hand, because the TS recorder is no longer in the tree. Input, dialogs, log, writes, `cases.json` and `MANIFEST.json` are untouched.
- `golden/check_wine/deltas.json` is now an object with one key, `discovery-rejection-is-no-wine-found`. The replay requires it documented and used, and the retired test-level `REJECTION_DELTA` is gone.
- `tests/utils_pieces.rs`: the scripting in `replay_check_wine` is factored into `script_deps`. New test `a_rejected_discovery_is_no_wine_found_and_the_default_download_carries_the_launch_on` holds the answer and writes against `check-alternatives-empty-download-success`.
- Task 2: the source todo is moved to `completed/` with a `## Resolution`.

## RED (commit 95836a275)

`cargo test -p gamelib-launch --test utils_pieces`: 5 passed, 2 failed, as expected.
- `every_golden_check_wine_case_replays`: `1 case(s) differ: check-alternatives-discovery-rejects: result want {"ok":false,...} got {"error":"failed"}` (49 compared, floor 49).
- `a_rejected_discovery_is_no_wine_found_and_the_default_download_carries_the_launch_on`: `a failed discovery is no wine found, not a failure: "failed"`.

## Results (GREEN)

- `utils_pieces`: 7 passed, 0 failed (baseline 6). The check_wine replay prints `compared 49 floor 49`.
- Whole crate: 307 passed, 0 failed (baseline 299 at plan time; other sessions added tests since).
- `cargo fmt -p gamelib-launch -- --check`: exit 0.
- `pnpm planning-gates`: 12/12.
- Clippy: see Deferred Issues.
- All grep and fixture-scope verify checks match their expected values (4 fixture paths, no input/manifest/Cargo/TS paths, 0 `FAILED` on code lines, 1 new log line).

## Commits

- `95836a275` test: golden, delta and replay (RED)
- `7b5c9ec42` fix: the op (GREEN), plus rustfmt of the new test's log line
- `6bb732800` docs: todo closed with its Resolution

## Deviations from Plan

None to the plan's behavior. One observation: `utils_pieces.rs` was reverted once mid-edit by something outside this task (the shared working tree), so the first round of edits had to be re-applied before the RED run. The committed result is as planned.

## Deferred Issues

`cargo +1.99.1 clippy -p gamelib-launch --all-targets -- -D warnings` fails with `for loop over a single element` at `tests/golden_launch.rs:928`. That file is not touched by this plan; it was last changed by another session's commit (`da7a005bf`, quick 261128-tpe). Clippy on this plan's own targets (`--lib --test utils_pieces`) exits 0. Not fixed here (out of scope).

## Notes

- `commits: 3` is this plan's three commits. `git rev-list --count` from the ledger base reads 8 because other sessions committed to `main` in the same window.
- `graphify update .` ran; no topology change.
- No threat flags: no new network, auth or file surface; the new log line is fixed text plus the category word (T-261128-tot-01).

## Known Stubs

None.

## Self-Check: PASSED

- Commits `95836a275`, `7b5c9ec42`, `6bb732800` are ancestors of HEAD.
- The six modified files and the moved todo exist.
