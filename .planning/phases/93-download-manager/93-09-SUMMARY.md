---
phase: 93-download-manager
plan: 09
subsystem: downloads
tags: [rust, tokio, golden-replay, stall-watchdog, notifications]

requires:
  - phase: 93-03
    provides: Catalog::t_count for the stall reason
  - phase: 93-06
    provides: the run golden family recorded from the TS
  - phase: 93-07
    provides: with_stall_timeout, WatchdogEvent, the Runner port
provides:
  - 'run::run_element, run::RunKind, run::stall_reason'
  - 'notify::process_notification'
  - 'ports::DownloadsCtx; RunError.timed_out'
  - 'tests/common/fakes.rs: FakeRunner, FakeHost, FakeEmitter, FakeClock scripted from a golden case'
affects: [93-10, 93-11, 93-12, 93-13, 93-17]

tech-stack:
  added: []
  patterns:
    - 'golden replay filtered by effect owner: the queue effects are dropped from the recording, an unclassified effect kind fails the test'
    - 'intended differences from the TS are per-case entries in deltas.json, applied to the recording and required to change something'

key-files:
  created:
    - src-tauri/crates/gamelib-downloads/src/run.rs
    - src-tauri/crates/gamelib-downloads/src/notify.rs
    - src-tauri/crates/gamelib-downloads/tests/common/fakes.rs
    - src-tauri/crates/gamelib-downloads/tests/golden_run.rs
  modified:
    - src-tauri/crates/gamelib-downloads/src/lib.rs
    - src-tauri/crates/gamelib-downloads/src/ports.rs
    - src-tauri/crates/gamelib-downloads/tests/common/mod.rs
    - src-tauri/crates/gamelib-downloads/tests/fixtures/golden/run/deltas.json

key-decisions:
  - 'A run that trips the watchdog has its token cancelled and its runner future moved to a task holding the registrant downloads-run-unwind until the runner answers'
  - 'A runner rejection has no port shape: it is an Error outcome with the reason in RunError.message, and a timeout is RunError.timed_out'
  - 'process_notification takes `paused: bool` as a fourth argument, because the queue state is the actor''s'

requirements-completed: [STO-04]

actuals:
  tokens: 14000
  tasks: 2
  commits: 2
commits: 2
plan_head_before: f222ec3bdd
plan_head_after: 15bb61ac89

coverage:
  - id: D1
    description: 'run_element and process_notification reproduce all 24 run goldens over the effects they own, times and order included'
    requirement: 'STO-04'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_run.rs#every_golden_replays_equal'
        status: pass
    human_judgment: false
  - id: D2
    description: 'A stall is shown with the catalogue plural reason and logged with the stable English line'
    requirement: 'STO-04'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_run.rs#install_stall_reason'
        status: pass
    human_judgment: false
  - id: D3
    description: 'An update runs under no watchdog, for every runner'
    requirement: 'STO-04'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_run.rs#update_never_starts_a_watchdog'
        status: pass
    human_judgment: false
  - id: D4
    description: 'A tripped run is cancelled, stays driven to its end and holds a shutdown registrant until then'
    requirement: 'STO-04'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_run.rs#a_tripped_run_is_cancelled_and_still_driven_to_its_end'
        status: pass
    human_judgment: false

duration: 4min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 09: Run sequence and outcome notification Summary

**The TS per-element run and `processNotification` ported to `gamelib-downloads` as `run_element` and `process_notification`, equal to all 24 recorded run goldens over the effects they own.**

## Performance

- **Duration:** about 4 min
- **Tasks:** 2
- **Files modified:** 8

## Accomplishments

- `run_element`: offline refusal, Epic outage dialog, GOG manifest removal, statuses, start toast, DLC warning, known-fix fetch, the runner call (install under the stall watchdog, update without) and the finally block in the TS order.
- `process_notification`: redist silent, paused or canceled, failed, finished, deferred, handed off to Steam, with the live-then-queued-then-appName title.
- `golden_run.rs` replays every case on a paused clock through fakes scripted from the case, comparing each step's effects and the runner calls left pending.

## Task Commits

1. **Task 1: Tracer, `install_done_toast`** - `2a1499a3dc` (feat)
2. **Task 2: Every run golden** - `15bb61ac89` (feat)

## Carry-forward checklist (wave 2)

- [x] Golden notes: DEBUG lines and the queue's own effects (including the last `running` send of a drained queue, which stays 93-11's) are outside the owned kinds. TS `Error: ...` text is reproduced by a rule in `fakes::outcome_of`. `cancel_at_first_tick` is unchanged here (parity): `run_element` does not read `cancel` before it calls the runner.
- [x] `with_stall_timeout` is passed `&mut run`; on a trip the run is cancelled and moved to a task that drives it to its end. `Err(Trip)` becomes an error outcome whose `RunError.message` is `Trip::message(label)`.
- [x] The caller owns the sender: `run_element` takes the `mpsc::Receiver<WatchdogEvent>`; the replay feeds `Progress` and `AwaitingUser` through it.

## Decisions Made

See `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] `RunError.timed_out`**
- **Found during:** Task 1
- **Issue:** the TS shows a fixed reason for a thrown timeout (`install_timeout_reason`), and the port had no way to say a runner timed out.
- **Fix:** added the field to `RunError`.
- **Commit:** `2a1499a3dc`

### Other differences

- `process_notification` has a fourth parameter, `paused: bool`.
- Three log lines the TS wrote under its `Backend` prefix are written under `DownloadManager` (`Host::log` has one prefix). Recorded in `golden/run/deltas.json`, which was not in `files_modified`.
- An update whose runner *resolves* an error with a message logs that message; the TS logged an empty string there. No golden has such a case.
- The verify commands ran in the worktree's default cargo target dir, as the dispatch brief requires, not in `../GameLib-gate-target`.

**Total deviations:** 1 auto-fixed, 4 noted. **Impact:** none on scope.

## Issues Encountered

None.

## User Setup Required

None.

## Next Phase Readiness

- **93-10 / 93-12:** `Runner::install` receives the element with `params.path` already without `'` and `params.sdlList` without empty entries; `Runner::update` receives `params.unattended` as a boolean. An adapter answers a timed-out request with `RunError.timed_out = true`.
- **93-10:** `ShellHost::fetch_known_fixes` logs its own failure (`Known fixes fetch failed for <app>: <error>`, Warning), and `ShellHost::dialog` raises the main window first (the goldens record `raiseWindow` before every dialog).
- **93-11:** `tests/common/fakes.rs` and the `apply_delta` helper in `golden_run.rs` are ready for the full-order replay; the three `deltas.json` entries apply there too. After a trip, a drain also names `downloads-run-unwind` until the runner answers.
- **93-13:** the `cancel_at_first_tick` fix, if made, is a `cancel.is_cancelled()` check in `run.rs` after the Epic outage check.

## Verification

- `cargo test -p gamelib-downloads`: pass (36 lib, 5 `golden_run`, 6 `golden_watchdog`).
- `cargo fmt --check -p gamelib-downloads`: clean. `cargo clippy -p gamelib-downloads --all-targets`: no warnings.
- `npx prettier --check` on `golden/run/deltas.json`: pass (the only written path prettier sees outside `.rs`).
- `jest run.oracle.test.ts`: 26/26, so the TS oracle still accepts the family with the new `deltas.json`.

## Self-Check: PASSED

- Created files present: `run.rs`, `notify.rs`, `fakes.rs`, `golden_run.rs`.
- Commits present on `wt/93-09`: `2a1499a3dc`, `15bb61ac89`.
