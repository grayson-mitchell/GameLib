---
phase: 93-download-manager
plan: 13
subsystem: downloads
tags: [rust, tokio, actor, golden-deltas, regression-tests]
status: complete

requires:
  - phase: 93-11
    provides: actor::spawn_actor, tests/common/fakes.rs (Scenario, replay_scenario)
  - phase: 93-06
    provides: the recorded queue goldens, quirk cases included
provides:
  - 'generation-guarded settles and one run per app in actor.rs'
  - 'tests/regressions.rs: 16 interleaving and wedge regressions'
  - 'deltas.json step deltas: effects (recorded ranges or literals), skip, results, file, pending'
affects: [93-14, 93-16, 93-17, 93-19]

actuals:
  tokens: 15562
  tasks: 3
  commits: 6

tech-stack:
  added: []
  patterns:
    - 'a start for an app whose aborted run is still unwinding is queued behind it; taking the start back makes that run the latest again'
    - 'a golden delta that only moves or drops effects cites [step, from, to] ranges of the recording'

key-files:
  created:
    - src-tauri/crates/gamelib-downloads/tests/regressions.rs
  modified:
    - src-tauri/crates/gamelib-downloads/src/actor.rs
    - src-tauri/crates/gamelib-downloads/src/run.rs
    - src-tauri/crates/gamelib-downloads/src/finished.rs
    - src-tauri/crates/gamelib-downloads/tests/golden_queue.rs
    - src-tauri/crates/gamelib-downloads/tests/golden_store.rs
    - src-tauri/crates/gamelib-downloads/tests/common/fakes.rs
    - src-tauri/crates/gamelib-downloads/tests/fixtures/golden/queue/deltas.json
    - src-tauri/crates/gamelib-downloads/tests/fixtures/golden/store/deltas.json

key-decisions:
  - 'A pause or a cancel drops the start queued behind the app''s aborted run and makes that run the latest again, so its settle is processed; without that a pause-resume-cancel would wedge the queue'
  - 'An advance onto a head whose app has a live run or a queued start is a no-op, whichever command or settle caused it'
  - 'The finished history is keyed on app name and runner, like the queue'
  - 'A cancel or pause that lands during the pre-run checks ends the run as abort without calling the runner'

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: 'A resume before the aborted run settled runs the head once more, records one outcome and removes it once'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/regressions.rs#fast_pause_resume'
        status: pass
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_queue.rs#every_golden_replays_equal'
        status: pass
    human_judgment: false
  - id: D2
    description: 'A settle of A never restarts a live head B (cancel then enqueue, cancel then resume, pause-cancel-resume)'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/regressions.rs#settle_never_restarts_live_head'
        status: pass
    human_judgment: false
  - id: D3
    description: 'The startup resume starts nothing unless idle, a head paused before it stays paused, and the prune still runs'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/regressions.rs#startup_once'
        status: pass
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/regressions.rs#pause_persisted_head_before_start'
        status: pass
    human_judgment: false
  - id: D4
    description: 'A pause of an empty queue changes nothing'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/regressions.rs#pause_when_idle_is_noop'
        status: pass
    human_judgment: false
  - id: D5
    description: 'Wedge mechanisms, a stall moving the queue on, first-tick cancel and both connectivity edges'
    verification:
      - kind: unit
        ref: 'cargo test -p gamelib-downloads --test regressions'
        status: pass
    human_judgment: false
  - id: D6
    description: 'Finished history keeps one entry per app name and runner'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_store.rs#every_golden_replays_equal'
        status: pass
    human_judgment: false
  - id: D7
    description: 'A cancel during the Epic outage check does not call the runner'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_queue.rs#every_golden_replays_equal (cancel_at_first_tick)'
        status: pass
    human_judgment: false

completed: 2026-12-17
plan_head_before: 3f37d1a9328e125db2eff0888d3136538b1e2629
plan_head_after: 1495786c6c0c6f18690972b668c317bf5e6dfb39
---

# Phase 93 Plan 13: Re-entrancy fixes and queue regressions Summary

**One run per app in the Rust download actor: a generation number drops the settle of a run that a resume superseded, the startup resume is gated on idle, an empty-queue pause is a no-op, each as a documented delta against the TS recordings.**

## Performance

- **Tasks:** 3, plus the two carry-forward fixes
- **Commits:** 6
- **Files changed:** 9 (excluding this summary)

## Task Commits

1. **Task 1: generation token, quirk 1** - `68160d5819` (fix)
2. **Task 2a: quirk 2, startup resume gated on idle** - `0594eb53b1` (fix)
3. **Task 2b: quirk 3, pause of an empty queue** - `e5f90343b0` (fix)
4. **Task 3: wedge, first-tick cancel, connectivity regressions** - `705644e8c1` (test)
5. **Carry-forward, wave 1: finished history keyed on app name and runner** - `87695fa100` (fix)
6. **Carry-forward, wave 3: cancel during the pre-run checks** - `1495786c6c` (fix)

## Deltas against the TS recordings

No golden was re-recorded. Each intended difference is an entry with prose in the family's `deltas.json`.

| Case | Commit |
|---|---|
| `queue/quirk_resume_before_abort_settled` | `68160d5819` |
| `queue/quirk_enqueue_in_startup_window` | `68160d5819` (the second start of `b`), rewritten in `0594eb53b1` (the second start of `a`) |
| `queue/pause_persisted_head_before_startup` | `0594eb53b1` |
| `queue/quirk_pause_stale_current` | `e5f90343b0` |
| `store/upsert_finished_replace_other_runner` | `87695fa100` |
| `queue/cancel_at_first_tick` | `1495786c6c` |

## Carry-forward checklist

- [x] Wave 1: decided to fix the appName-only `upsert_finished` key, own commit with a golden delta
- [x] Wave 2: delta recorded for `pause_persisted_head_before_startup`
- [x] Wave 3: `cancel.is_cancelled()` check in `run.rs` after the Epic outage check, install and update, with a delta
- [x] Wave 4: in-flight runs stay in `Actor.runs`, superseded settles are dropped in `Actor::settled`, `Actor::stop` cancels and marks them

## Deviations from Plan

**1. [Rule 3 - Blocking] The replay needed a richer delta format**
- `tests/common/fakes.rs` could apply only a log-prefix delta. It now also applies per-step `effects`, `results`, `skip`, `file` and `pending`, and fails a replacement that equals the recording. Commit `68160d5819`.

**2. [Scope from carry-forward] Files beyond `files_modified`**
- `finished.rs`, `golden_store.rs` and `golden/store/deltas.json` for the wave-1 item; `run.rs` for the wave-3 item.

**3. [Verify environment] Cargo ran in the worktree's own target dir**
- The task `<verify>` blocks export a shared `GameLib-gate-target`; the dispatch brief requires the worktree's default target dir. The same commands ran without the export.

**Total deviations:** 3. **Impact:** none on the planned behaviour.

## Notes for later plans

- **93-17 (cutover):** the renderer clears history by writing the store itself (`src/frontend/state/downloadsState.ts`, `clearFinished` / `clearFinishedItem` -> `downloadManagerStore.set('finished', ...)`). The actor holds `finished` in memory and writes the whole list on the next settle, so after the cutover cleared entries would come back unless clearing goes through the actor. `clearFinishedItem` also filters on app name alone, which now removes both stores' entries for one app name.
- **93-16 / 93-17:** a queued resume waits for the aborted run of its app to settle. An install that ignores its abort is ended by the stall watchdog; an update has no watchdog (D-06), so an update runner adapter must answer once its cancel token fires.

## Issues Encountered

None.

## User Setup Required

None.

## Self-Check: PASSED

- `regressions.rs` and this plan's six commits exist on `wt/93-13`
- `cargo test -p gamelib-downloads`: 36 + 9 + 6 + 1 + 6 + 16 tests pass
- `cargo fmt --check -p gamelib-downloads` clean; clippy clean on the crate
