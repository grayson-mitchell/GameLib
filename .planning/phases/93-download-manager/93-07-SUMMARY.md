---
phase: 93-download-manager
plan: 07
subsystem: downloads
tags: [rust, tokio, stall-watchdog, golden-replay]
requires:
  - phase: 93-01
    provides: watchdog goldens recorded from the TS
  - phase: 93-02
    provides: gamelib-downloads crate and the Runner port
provides:
  - 'watchdog::with_stall_timeout, Watchdog, WatchdogEvent, Trip, INSTALL_NO_PROGRESS_TIMEOUT'
  - 'Runner::abortable (the TS aborts.has)'
  - 'tests/common golden loader for later replays in this crate'
affects: [93-09, 93-10, 93-12, 93-14]
tech-stack:
  added: []
  patterns:
    - 'golden replay on tokio paused clock: effects recorded with virtual atMs'
key-files:
  created:
    - src-tauri/crates/gamelib-downloads/src/watchdog.rs
    - src-tauri/crates/gamelib-downloads/tests/common/mod.rs
    - src-tauri/crates/gamelib-downloads/tests/golden_watchdog.rs
  modified:
    - src-tauri/crates/gamelib-downloads/src/lib.rs
    - src-tauri/crates/gamelib-downloads/src/ports.rs
key-decisions:
  - 'The window is a constant with no parameter, so a per-runner window cannot be expressed (D-06)'
  - 'WatchdogEvent carries app_name and with_stall_timeout drops events for other apps'
  - 'with_stall_timeout builds its own Watchdog, so last percent and bytes are fresh per run'
requirements-completed: [STO-04]
actuals:
  tokens: 7340
  tasks: 2
  commits: 2
commits: 2
plan_head_before: fbd06dfdc09ae1a01d9e86a17d32b02bfe7ab9d3
plan_head_after: 6ada09be7be87b2e0b44cab92712a41641d78bcb
duration: 6min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 07: Stall watchdog Summary

**The 8-minute no-progress watchdog in `gamelib-downloads`, equal to the TypeScript on all 22 recorded goldens including effect order and virtual times.**

## Accomplishments

- `Watchdog` state machine plus `with_stall_timeout`, which selects on the run, the event channel and the deadline.
- On a trip it asks `Runner::abortable`, aborts if registered and logs either line, then returns `Err(Trip)`.
- All 22 watchdog goldens replay equal, with count and floor asserted and `deltas.json` asserted empty.
- Named tests for D-05, D-06, D-07, unmatched and nested waits, T-93-11, and a resumed run opening below the paused run's percent.

## Task Commits

1. Task 1 (tracer): `36e95c2ccb` (feat)
2. Task 2: `6ada09be7b` (test)

## Carry-forward checklist

- [x] `Runner::abortable` added to `ports.rs` (required method).
- [x] Watchdog state is fresh per run; held by `each_run_starts_fresh` (23.48% then 18.96%).

## Deviations from Plan

None in the code. The `<verify>` commands were run with the worktree's default cargo target dir, as the executor brief directs, instead of the plan's shared `../GameLib-gate-target`.

## Notes for later plans

- `with_stall_timeout(app, run_future, events, runner, element, log)` answers `Result<F::Output, Trip>`; `Trip::message(label)` is the TS failure text.
- A future passed by value is dropped on a trip. In the TS the install promise keeps running after the race, so 93-09 should pass `&mut run` and decide how the run unwinds.
- The caller owns the sender and must feed it `WatchdogEvent::Progress` with the `GameStatus` object (the watchdog reads `status.progress`) and `WatchdogEvent::AwaitingUser` around waits on the user. A closed channel does not disarm the window.

## Known Stubs

None.

## Self-Check: PASSED

- All five listed files exist; commits `36e95c2ccb` and `6ada09be7b` are ancestors of HEAD.
- `cargo test -p gamelib-downloads`: 36 lib + 6 golden tests passed; `cargo fmt --check -p gamelib-downloads` clean; clippy clean.
