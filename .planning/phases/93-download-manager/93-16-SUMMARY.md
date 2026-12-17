---
phase: 93-download-manager
plan: 16
subsystem: downloads
tags: [rust, tokio, actor, golden-deltas, regression-tests, persistence]
status: complete

requires:
  - phase: 93-13
    provides: generation-guarded settles, one run per app, the step-delta format of deltas.json
provides:
  - 'userPaused on the queue head: a user pause survives a restart (D-01)'
  - 'the handle quitting flag read on every settle and every start: a quit resumes on the next startup (D-02)'
  - 'the offline startup hold: a relaunch while offline auto-pauses the head and resumes it online (D-02)'
  - 'DMQueueElement.userPaused? in src/common/types.ts'
affects: [93-17, 93-20]

actuals:
  tokens: 15958
  tasks: 3
  commits: 3
plan_head_before: 862c200897537291bfa90321112e7be444ba62a9
plan_head_after: c4d555370a8d17aa0f08b8b9035ed54dce4f5e21

tech-stack:
  added: []
  patterns:
    - 'a test holds the actor inside a fake Host::log call to order a run report ahead of a queued command'

key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-downloads/src/actor.rs
    - src-tauri/crates/gamelib-downloads/tests/regressions.rs
    - src-tauri/crates/gamelib-downloads/tests/common/fakes.rs
    - src-tauri/crates/gamelib-downloads/tests/golden_queue.rs
    - src-tauri/crates/gamelib-downloads/tests/golden_run.rs
    - src-tauri/crates/gamelib-downloads/tests/fixtures/golden/queue/deltas.json
    - src-tauri/crates/gamelib-downloads/tests/fixtures/golden/run/deltas.json
    - src/common/types.ts

key-decisions:
  - 'A Pause that arrives after mark_quitting is part of the quit and does not set userPaused'
  - 'A re-enqueue of the paused head keeps its userPaused; an incoming element cannot set it'
  - 'The online edge after an offline startup hold resumes as a startup loop, so a Steam head behind a cancelled held head stays deferred'

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: 'A download the user paused is still paused after a restart, until Resume'
    requirement: STO-04
    verification:
      - kind: integration
        ref: 'tests/regressions.rs#persisted_pause, #startup_prunes_under_flagged_head, golden queue/user_pause_then_restart_today'
        status: pass
    human_judgment: false
  - id: D2
    description: 'A quit keeps the head queued and unfinished however the quit and the run settle interleave, and the next startup resumes it'
    requirement: STO-04
    verification:
      - kind: integration
        ref: 'tests/regressions.rs#quit_resumes_on_startup, #quit_settle_before_command_drain, #quit_mark_with_full_channel, #quit_kill_only, golden queue/quit_mid_download_today'
        status: pass
    human_judgment: false
  - id: D3
    description: 'A relaunch while offline holds a non-Steam head and resumes it online; a Steam head stays deferred'
    requirement: STO-04
    verification:
      - kind: integration
        ref: 'tests/regressions.rs#relaunch_offline_then_online, #relaunch_offline_steam_head_deferred, golden queue/startup_offline_today'
        status: pass
    human_judgment: false
  - id: D4
    description: 'Pause, quit and offline behaviour in the running app'
    requirement: STO-04
    verification: []
    human_judgment: true
    rationale: 'The Rust queue is not yet wired to the renderer (93-17); the live checks are owed to the Phase 98 gate (D-09)'

duration: not measured
completed: 2026-12-17
---

# Phase 93 Plan 16: Persisted pause, quit and offline relaunch Summary

**A user pause is persisted as `userPaused` on the queue head, a quit is read from the handle's synchronous flag so it never finishes or drops the head, and a relaunch while offline holds the head as an auto-pause until the app is online.**

## Task Commits

1. **Task 1: D-01 persisted user pause** - `49a3b648ce`
2. **Task 2: D-02 quit through the quitting flag, startup regressions** - `c139501587`
3. **Task 3: D-02 relaunch while offline** - `c4d555370a`

## Verification

- `cargo test -p gamelib-downloads`: all suites pass (36 unit, 9 golden_queue, 6 golden_run, 1 golden_store, 6 golden_watchdog, 30 regressions).
- `cargo fmt --check -p gamelib-downloads` clean.
- `pnpm codecheck` clean; `npx prettier --check src/common/types.ts` clean. The fixture JSON is prettier-ignored.
- `quit_settle_before_command_drain` (the one multi-thread, real-time test) passed 60 consecutive repeats.
- Ran in the worktree's own target dir, per the executor brief, not the plan's `GameLib-gate-target`.

## Deltas recorded

- The three planned: `user_pause_then_restart_today` (D-01), `quit_mid_download_today` (D-02), `startup_offline_today` (D-02; replaces its earlier log-prefix-only delta).
- Also needed by D-01, because every golden that pauses now sees the flag write: new entries for `queue/pause_then_resume`, `queue/offline_while_user_paused` and `run/install_abort_paused`; extended entries for `queue/pause_persisted_head_before_startup` and `queue/quirk_resume_before_abort_settled`.

## Deviations from Plan

**1. [Rule 3 - Blocking] D-01 touches more goldens than the three named**
- **Issue:** the pause is persisted, so each recorded pause gains a store write and a flagged head.
- **Fix:** the extra delta entries above. `golden_run.rs`'s filtered replay now expects a delta to apply only if it has a `logPrefix`; the full-order replay of the same case still holds it to changing something.
- **Files:** both `deltas.json`, `golden_run.rs`
- **Commit:** `49a3b648ce`

**2. [Rule 3 - Blocking] No `#[cfg(test)]` seam in actor.rs**
- **Issue:** `regressions.rs` is an integration test, which links the crate without `cfg(test)`, so such a seam would be invisible to it.
- **Fix:** the command-receive hold is in the fakes (`FakeHost::hold_at_log`): the actor is held inside a `Host::log` call on a multi-thread runtime. No production code exists for it.
- **Files:** `tests/common/fakes.rs`, `tests/regressions.rs`
- **Commit:** `c139501587`

**3. [Rule 2 - Missing critical] Online edge after a startup hold**
- **Issue:** with the hold set as a plain auto-pause, cancelling the held head and then coming online would have auto-started a Steam head queued behind it, against D-03.
- **Fix:** `held_at_startup` makes that resume a startup loop. Covered in `relaunch_offline_steam_head_deferred`.
- **Commit:** `c4d555370a`

## Issues Encountered

None.

## Notes for later plans

- **93-17:** a `pauseCurrentDownload` that reaches the Rust queue before `mark_quitting` is a user pause and is persisted. When `stdinEofRelease.ts` is re-pointed, its quit path must mark the quit first or send no pause at all.
- **Wave 5 obligation (checked, no change here):** the update adapters in `downloads_runners.rs` and `downloads_steam.rs` wait through `cancel_until_settled`, which re-signals the abort until the op answers. An update op that ignores its abort would still hold a queued resume for ever.
- **Not covered by this plan:** the offline hold is on the startup loop only. An enqueue inside the 5 s before `Startup`, while offline, still starts the persisted head, which then fails its run's offline check and leaves the queue as an error.

## User Setup Required

None.

## Self-Check: PASSED

- Commits `49a3b648ce`, `c139501587`, `c4d555370a` are on `wt/93-16`.
- All modified files listed above exist; all acceptance greps returned their expected counts.
