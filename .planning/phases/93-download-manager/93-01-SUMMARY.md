---
phase: 93-download-manager
plan: 01
subsystem: testing
tags: [jest, golden, oracle, download-manager, stall-watchdog, store]

requires: []
provides:
  - TypeScript oracle harness for the download manager (runWatchdogScenario, runStoreScenario)
  - watchdog golden family (22 cases) recorded from the unmodified TS
  - store golden family (15 cases) for store/download-manager, recorded from the unmodified TS
affects: [93 Rust watchdog port, 93 Rust store port, 93 queue and run golden families]

actuals:
  tokens: 45959
  tasks: 2
  commits: 2

tech-stack:
  added: []
  patterns:
    - "Log lines captured in call order by re-binding a recording LogTransport (bindLogTransport pumps synchronously)"
    - "Global setTimeout/clearTimeout driven by createFakeClock, Date faked by jest and moved in lockstep"

key-files:
  created:
    - src/backend/testUtils/downloadQueueOracle/harness.ts
    - src/backend/testUtils/downloadQueueOracle/__tests__/watchdog.oracle.test.ts
    - src/backend/testUtils/downloadQueueOracle/__tests__/store.oracle.test.ts
    - src-tauri/crates/gamelib-downloads/tests/fixtures/golden/watchdog/
    - src-tauri/crates/gamelib-downloads/tests/fixtures/golden/store/
  modified:
    - .prettierignore
    - src/backend/testUtils/goldenIo.ts

key-decisions:
  - "Goldens record the TS order as it is: a trip logs, then aborts, then rejects"
  - "addToFinished is private, so store cases reach it through initQueue() over persisted update elements with scripted game outcomes"
  - "goldenIo does not count a family's deltas.json as a case id"

patterns-established:
  - "Phase 93 golden case shape: { family, case, input, effects | steps }; input is the replayable scenario, times are atMs relative to the pinned instant"
  - "Store golden steps: one per input, with the ordered effects (store frames, emits, log lines), the read result when there is one, and the store file's text afterwards"

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: "Watchdog golden family: advance rule, heartbeat, controller-gated abort, 8-minute window for every runner, awaiting-user depth counting"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "src/backend/testUtils/downloadQueueOracle/__tests__/watchdog.oracle.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "Store golden family: queue and finished row shapes, prune and its warning, upsert replace and append, delete-then-set, unknown keys"
    requirement: "STO-04"
    verification:
      - kind: unit
        ref: "src/backend/testUtils/downloadQueueOracle/__tests__/store.oracle.test.ts"
        status: pass
    human_judgment: false

duration: 4min
completed: 2026-12-17
status: complete
plan_head_before: 4060a94edbaf9a885a83553dc5deef04557aa956
plan_head_after: 67ec8d5d754e98d5f486cdd62e6bf80bf83b2bbc
---

# Phase 93 Plan 01: Watchdog and store golden families Summary

**37 byte-exact goldens (22 watchdog, 15 store) recorded from the unmodified TypeScript `withStallTimeout` and `createDownloadQueue`, through a reusable fake-HOME oracle harness with no module mocks**

## Performance

- **Tasks:** 2
- **Task commits:** 2
- **Files under `src/backend/downloadmanager` changed:** 0

## Accomplishments

- `runWatchdogScenario` runs the real watchdog on a FakeClock and records log lines, the abort call, the rejection or resolution, and the listener counts left behind.
- `runStoreScenario` runs the real queue over the real `stores.ts` definition and records every store write, renderer emit and log line in order, plus the store file's text after each input.
- Both families carry `MANIFEST.json` (floor = count) and a `deltas.json` of `{}`.

## Task Commits

1. **Task 1: Tracer, harness and one watchdog trip case** - `7d11f2cdfc` (test)
2. **Task 2: Full watchdog and store families** - `67ec8d5d75` (test)

## Verification

- `pnpm codecheck` clean; both oracle tests pass in compare mode (43 tests); scoped `prettier --check` clean.
- `pnpm find-deadcode` reports no finding for the new files; `fakeHomeIsolation.test.ts` passes.
- The fixture root is prettier-ignored; no diff under `src/backend/downloadmanager` against `6942ca714b`.

## Deviations from Plan

**1. [Rule 3 - Blocking] `goldenIo` counted `deltas.json` as a golden case**
- **Found during:** Task 1
- **Issue:** `committedCaseIds` excluded only `MANIFEST.json`, so `assertManifest` would fail on a family with a `deltas.json` and `syncManifest` would delete it.
- **Fix:** exclude `deltas.json` too. Its two existing consumers' tests pass unchanged.
- **Files modified:** `src/backend/testUtils/goldenIo.ts` (not in the plan's `files_modified`)
- **Committed in:** `7d11f2cdfc`

**2. [Plan text vs TS] Order of effects in `trip_with_controller`**
- **Found during:** Task 1
- **Issue:** the task's behavior line lists "abort call, then the rejection, then the log line". The TS logs `Stall watchdog aborting in-flight download ...` first, then calls abort, then rejects.
- **Fix:** none to the TS (D-11). The golden records log, abort, reject, and a test asserts that order. The must-have (abort before reject) holds.

**Total deviations:** 2 (1 blocking fix, 1 plan-text correction). No scope creep.

## Issues Encountered

None.

## User Setup Required

None.

## Next Phase Readiness

Behaviour the goldens pin that a Rust port must copy first (D-11: parity, then fix in its own commit if judged a quirk):

- `removeFromQueue` for an appName that is not queued writes nothing but still emits a `done` status update, the log line and `changedDMQueueInformation` (`remove_from_queue_delete_then_set`, step 1).
- `upsertFinished` matches on `appName` alone, so an entry from another runner with the same id is replaced (`upsert_finished_replace_other_runner`).
- `status ?? 'abort'` applies only to the replace branch: an appended element with an undefined status is stored with no `status` key (`upsert_finished_append_undefined_status`).
- The prune warning names an element with no `params`, and a `null` element, as `undefined` (`prune_unknown_runner`).

## Self-Check: PASSED

- Created files exist on disk and are committed; commits `7d11f2cdfc` and `67ec8d5d75` are ancestors of HEAD.
