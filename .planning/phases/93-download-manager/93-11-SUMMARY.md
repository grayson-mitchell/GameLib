---
phase: 93-download-manager
plan: 11
subsystem: downloads
tags: [rust, tokio, actor, golden-replay, parity]
status: complete

requires:
  - phase: 93-06
    provides: the queue and run golden families recorded from the TS
  - phase: 93-09
    provides: run::run_element, notify::process_notification, DownloadsCtx, tests/common/fakes.rs
provides:
  - 'actor::spawn_actor(ctx, store, startup_state) -> DownloadsHandle'
  - 'store::DownloadStore::{observed, has_queue}, store::StoreWrite'
  - 'ports::RunOutcome.unreported, RunOutcome::unreported()'
  - 'tests/common/fakes.rs: Scenario, replay_scenario (the assembled actor over a golden case and a real store row)'
affects: [93-12, 93-13, 93-16, 93-17]

actuals:
  tokens: 18560
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - 'the TS initQueue loop split at its awaits: advance, head_checked, settled; isStartup travels with the continuation'
    - 'a spawned run signals its first poll, so what it does before its first wait precedes the next command, as the TS synchronous prefix did'

key-files:
  created:
    - src-tauri/crates/gamelib-downloads/src/actor.rs
    - src-tauri/crates/gamelib-downloads/tests/golden_queue.rs
    - src-tauri/crates/gamelib-downloads/tests/golden_store.rs
  modified:
    - src-tauri/crates/gamelib-downloads/src/lib.rs
    - src-tauri/crates/gamelib-downloads/src/store.rs
    - src-tauri/crates/gamelib-downloads/src/ports.rs
    - src-tauri/crates/gamelib-downloads/src/notify.rs
    - src-tauri/crates/gamelib-downloads/tests/golden_run.rs
    - src-tauri/crates/gamelib-downloads/tests/common/fakes.rs
    - src-tauri/crates/gamelib-downloads/tests/fixtures/golden/queue/deltas.json

key-decisions:
  - 'startup_state is the QueueState until the first command; production passes QueueState::Idle'
  - 'A run that settles other than done after the shutdown token is cancelled is not settled: the head stays queued, nothing is notified or recorded, and no next run starts'
  - 'Pause and a running cancel also cancel the token of every in-flight run of that app, beside abort and stop'
  - 'A TS outcome with status undefined is RunOutcome::unreported(), so the two statusless store goldens replay without a delta'

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: 'Every queue golden (29) replays equal through the actor in full order, quirk cases included'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_queue.rs#every_golden_replays_equal'
        status: pass
    human_judgment: false
  - id: D2
    description: 'Every store golden (15) replays with the same key writes in order and the same document over a real StoreHost row'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_store.rs#every_golden_replays_equal'
        status: pass
    human_judgment: false
  - id: D3
    description: 'Every run golden (24) replays through spawn_actor in full order with no effect kind filtered out'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_run.rs#run_family_full_order'
        status: pass
    human_judgment: false
  - id: D4
    description: 'A run holds the downloads-run registrant and an exit drain cancels it'
    verification:
      - kind: unit
        ref: 'src-tauri/crates/gamelib-downloads/tests/golden_queue.rs#run_holds_shutdown_registrant'
        status: pass
    human_judgment: false
  - id: D5
    description: 'Edge behaviour: empty info, resume on empty, FIFO and finished order, dedupe in place, pause mid-run keeps the head'
    verification:
      - kind: unit
        ref: 'cargo test -p gamelib-downloads --test golden_queue'
        status: pass
    human_judgment: false

completed: 2026-12-17
plan_head_before: 9836be86f7
plan_head_after: b7300e173216df6d8f3ac89ae9dedc3d65b2b33b
commits: 3
---

# Phase 93 Plan 11: Queue actor Summary

**The download queue as one tokio actor over the store row and the ports, equal to the TypeScript on all 29 queue, 15 store and 24 run goldens.**

## Accomplishments
- `spawn_actor`: persists, then emits, then publishes; runs, size lookups and the Steam head check are spawned off the loop.
- Queue goldens replay in full order, including the three `quirk_*` cases (two loops starting one head twice is reproduced, for 93-13 to fix).
- Store goldens replay through the actor against a real `StoreHost` row; run goldens replay through the actor with nothing filtered.

## Task Commits
1. Tracer, actor and one golden: `096714acd9`
2. Every queue golden (the parity commit): `ddbbf98644`
3. Store goldens and run goldens in full order: `b7300e1732`

## What the replay does not compare as recorded
- `queue/deltas.json` has one new entry: `startup_offline_today`, the Backend log prefix (same delta as 93-09's run entries). The 3 run deltas are applied unchanged.
- A recorded `steaminstall_delete_cancelled` request is compared by app id: known installs and protected roots are built by the shell's adapter.
- The store family compares store writes, renderer sends and log lines (all that oracle's harness recorded) and the document without `__internal__`.
- Seeded rows are written stamped `schemaVersion: 3`. Unstamped, `gamelib-store` migrates the file on open and strips unknown `params.gameInfo` keys.
- The size lookup, the GOG redistributables element and the folder delete are host calls; the fakes reproduce their recorded effects.
- `quit` is replayed as the TS shell did it (a `Pause` when running, then `abortAll`).

## Deviations from Plan

**1. [Rule 3 - Blocking] `store.rs` gained a write observer and `has_queue`** (096714acd9). `Store::on_change` does not fire for a set of an equal value, which the goldens record; `has_queue` is the TS `has('queue')` guard.

**2. [Rule 3 - Blocking] `RunOutcome.unreported`** in `ports.rs`, honoured by `notify.rs` (096714acd9). Two store goldens record a run that answered no status.

**3. [Rule 2 - Missing critical] Guards the TS loop did not have** (096714acd9), none reached by a golden:
- a settle other than `done` after the exit cancelled the token leaves the head queued (otherwise an exit drops the download);
- a head with no app name or runner is dropped (otherwise the loop spins on it);
- a failed store write ends the loop and emits nothing (otherwise the same head reruns);
- a Steam head check answered after the head changed re-reads the head, and an enqueue re-reads the queue after its size lookup (otherwise the stale copy overwrites newer entries);
- a size lookup that fails enqueues with `?? MB`.

**Total deviations:** 3 (2 blocking, 1 missing-critical). No package added.

## Known Stubs
- `actor.rs`, `Command::BridgeSettled` arm is a no-op: nothing sends it until the shell's runner adapters exist.
- `actor.rs`, the quitting flag is held and not read: 93-16 reads it, as planned.

## Notes for later plans
- 93-13: in-flight runs are `Actor.runs` (id, startup flag, element, token, watchdog sender); `settled` is where a superseded settle is dropped. `stop` already cancels every in-flight run of the current app.
- 93-16: the flag is `Actor._quitting`. `advance` already starts nothing once the shutdown token is cancelled, and `settled` already leaves a cancelled non-done run queued.
- 93-17: the adapters own what the fakes reproduce: `size_text` (Steam appdetails, installed fast path, numeric-id guard, legendary third-party), `gog_redist_element` (Windows only, with dependencies), `cancel_delete` (Steam safety inputs, non-Steam `folder_name` removal). Call `spawn_actor` on a tokio runtime.

## Verification
- `cargo test -p gamelib-downloads`: all binaries pass (three further repeats clean).
- `cargo clippy -p gamelib-downloads --all-targets -- -D warnings` clean; `cargo fmt --check` clean; prettier clean on `queue/deltas.json`.
- Run in the worktree's own target dir per the dispatch brief.

## Self-Check: PASSED
- Created files present, commits `096714acd9`, `ddbbf98644`, `b7300e1732` on `wt/93-11`.
