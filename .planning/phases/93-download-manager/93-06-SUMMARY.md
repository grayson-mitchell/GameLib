---
phase: 93-download-manager
plan: 06
subsystem: testing
tags: [jest, golden, oracle, download-manager, download-queue, parity]

requires:
  - phase: 93-download-manager
    provides: "93-01 oracle harness (recorder, case env, goldenIo, golden root)"
provides:
  - runQueueScenario / QueueScenario over the real createDownloadQueue with fake deps
  - queue golden family (29 cases) recorded from the unchanged TS
  - run golden family (24 cases) recorded from the unchanged TS
affects: [93-09 Rust queue replay, 93-11 Rust run replay, 93-13 pause-before-startup fix, 93-16 D-01/D-02 delta]

actuals:
  tokens: 245379
  tasks: 2
  commits: 2

tech-stack:
  added: []
  patterns:
    - "The backend jest project auto-mocks i18next with a key echo: the harness loads the real one with jest.requireActual and swaps `t` on the mock object for the length of a scenario"
    - "Runner calls block on a pending list until a `settle` step ends the oldest call for that appName, so overlapping runs of one head are recordable"

key-files:
  created:
    - src/backend/testUtils/downloadQueueOracle/__tests__/queue.oracle.test.ts
    - src/backend/testUtils/downloadQueueOracle/__tests__/run.oracle.test.ts
    - src-tauri/crates/gamelib-downloads/tests/fixtures/golden/queue/
    - src-tauri/crates/gamelib-downloads/tests/fixtures/golden/run/
  modified:
    - src/backend/testUtils/downloadQueueOracle/harness.ts

key-decisions:
  - "quit is recorded through the real releaseOnStdinEof; only its own `[sidecar]` log lines are left out of the golden"
  - "Fixture files are watched and reported as `fileRemoved` effects at the end of the step that removed them"
  - "Scripted rejections carry no stack frames, because the logger prints a logged error's stack and frames are host paths"

patterns-established:
  - "Queue/run golden shape: { family, case, input, steps: [{ effects, result? }], file, pending }; `{home}` stands for the fake HOME in input and recording; `file` is the store document after the last step; `pending` lists runner calls never settled"

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: "Queue golden family: enqueue, sizes, dedupe, redist, remove, pause/resume, cancel with and without delete, startup cases, offline/online, the re-entrancy quirks, today's quit and restart"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "src/backend/testUtils/downloadQueueOracle/__tests__/queue.oracle.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "Run golden family: install and update outcomes through the queue, offline, Epic outage, GOG manifest delete, stall and timeout reasons, Steam error dialog, hand-offs, known-fix fetch"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "src/backend/testUtils/downloadQueueOracle/__tests__/run.oracle.test.ts"
        status: pass
    human_judgment: false

duration: 15min
completed: 2026-12-17
status: complete
plan_head_before: fbd06dfdc09ae1a01d9e86a17d32b02bfe7ab9d3
plan_head_after: bc0c3e21ec9fec877f8b9828b0d045877ea8c40c
---

# Phase 93 Plan 06: Queue and Run Golden Families Summary

**53 goldens (29 queue, 24 run) recorded from the unchanged TypeScript download queue through `runQueueScenario`, with store writes, frontend sends, bus events, notifications, dialogs, runner calls, Rust calls and log lines in one ordered effect list**

## Performance

- **Duration:** about 15 min
- **Completed:** 2026-12-17
- **Tasks:** 2
- **Files:** 3 TypeScript files plus the two golden folders

## Task Commits

1. **Task 1: Tracer, `runQueueScenario` and one enqueue-run-finish case** - `0f537892d9` (test)
2. **Task 2: The queue and run families in full** - `bc0c3e21ec` (test)

## What the goldens show (for the replay and the fix plans)

- A queue that drains sends its last `changedDMQueueInformation` with state `running`. `idle` is set after the loop with no send (`single_enqueue_runs_and_finishes`, step 2).
- Pattern 2.1 is reachable (`quirk_resume_before_abort_settled`): two `install` calls for one head; the first run's abort is notified as canceled, recorded `abort` and removes the head while the second run is going.
- Pattern 2.2 is reachable (`quirk_enqueue_in_startup_window`): the head is installed twice, and after both settle there are two pending `install` calls for the second element.
- Pattern 2.3 is reachable (`quirk_pause_stale_current`): pause on the drained queue aborts and stops the finished game, and the next enqueue does not start until Resume.
- A fourth one (`cancel_at_first_tick`): a cancel in an Epic run's first tick, while the outage check is awaited, removes the row and sends the abort, then `install()` is called anyway and finishes as `done`.
- `pause_persisted_head_before_startup`: the pause aborts and stops the seeded head and sets `paused`; `initQueue(true)` then starts it.
- `startup_offline_today`: the head is notified as failed, recorded `error` and removed.
- A deduped replacement row has no `size` (`dedupe_replaces_in_place`): the size lookup runs for new rows only.
- A stall trip on a game with a registered controller sends two aborts, one from the watchdog and one from the run's `finally` (`install_stall_reason`).
- The stall and error reason reaches the user only for Steam (dialog). A non-Steam run logs it (`install_error_failed`).

## Verification

- `pnpm codecheck` clean.
- All four oracle suites pass in compare mode (101 tests); queue and run also pass in-band under `TZ=America/Los_Angeles`.
- `npx prettier --check` clean on the three TypeScript files. The golden folders are prettier-ignored, so no formatter check applies to them.
- `git diff fbd06dfdc0 -- src/backend/downloadmanager` is empty: no TS quirk was changed. No `jest.mock` in the new code.
- Acceptance: one `runQueueScenario` export; 29 queue goldens (>= 26); both relaunch goldens present; 24 run goldens (>= 16); floors equal counts; both `deltas.json` are `{}`.

## Deviations from Plan

**1. [Rule 2 - Coverage] Six run cases beyond the listed 18**
- `install_steam_thrown_reason`, `install_steam_error_unknown_reason`, `install_stall_after_progress_and_wait`, `update_offline`, `update_error_result`, `update_error_thrown`: branches of `utils.ts` the listed cases did not reach.
- **Committed in:** `bc0c3e21ec`

Otherwise the plan was executed as written. `QueueScenario` has three steps beyond the plan's list, which its cases need: `quit`, `restart` and `burst` (several steps in one tick, for `cancel_at_first_tick`).

## Issues Encountered

- The first recording of `size_steam_store` held a stack trace with a host path, from a rejected Rust call the TS logs with its stack. Scripted rejections now carry a frame-less stack; no golden contains a host path.
- `graphify update .` was not run: `graphify-out/` is gitignored and absent from this worktree. Run it on main after the merge.

## Known Stubs

None.

## Next Phase Readiness

- 93-09 and 93-11 can replay `golden/queue` and `golden/run`. Log lines include DEBUG lines and TS-rendered error text (for example `Error: shell-not-ready`); a replay that does not compare those must say so in `deltas.json` or filter them by rule.
- 93-13 changes `pause_persisted_head_before_startup`; 93-16 changes `startup_offline_today`, `user_pause_then_restart_today` and possibly `quit_mid_download_today`. Each is a delta against these files.

## Self-Check: PASSED

- `run.oracle.test.ts`, `queue.oracle.test.ts`, `golden/queue/MANIFEST.json`, `golden/run/MANIFEST.json` exist.
- Commits `0f537892d9` and `bc0c3e21ec` are ancestors of HEAD.
