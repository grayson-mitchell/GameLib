---
phase: 93-download-manager
plan: 05
subsystem: infra
tags: [download-manager, dependency-injection, quit, sidecar]

requires: []
provides:
  - 'DownloadQueueClient (enqueue, info, isRunning, markQuitting) and createTsQueueClient in src/backend/downloads/queueClient.ts'
  - 'ManagerDeps.getQueueClient, replacing ManagerDeps.getDownloadQueue'
  - 'Quit order: markQuitting is awaited on Yes before teardownAll, the kills and abortAll'
affects: [93-08, 93-17, 93-21]

actuals:
  tokens: 6200
  tasks: 3
  commits: 3
commits: 3
plan_head_before: 4060a94edbaf9a885a83553dc5deef04557aa956
plan_head_after: 5754e1d47f89697271d19d9b7af2f835139909c2

tech-stack:
  added: []
  patterns:
    - 'Queue access is an async client interface; the TS implementation is structural and imports nothing from backend/downloadmanager'

key-files:
  created:
    - src/backend/downloads/queueClient.ts
    - src/backend/downloads/__tests__/queueClient.test.ts
  modified:
    - src/backend/services/types.ts
    - src/backend/services/managerDeps.ts
    - src/backend/testUtils/testServices.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/storeManagers/index.ts
    - src/backend/storeManagers/gog/router/gogRouterGame.ts
    - src/backend/storeManagers/gog/mirror/oneWayFrames.ts
    - src/backend/storeManagers/steam/bridge/bridgeLaunchUpdateGate.ts
    - src/backend/macArch/recovery.ts
    - src/backend/quitHandler.ts

key-decisions:
  - 'A rejected isRunning() read is treated as running, so the quit dialog asks (same fail-closed rule as the game and bridge-hosting reads)'
  - 'A rejected info() read enqueues nothing: auto-update and the two GOG redist callers log it where they log a refused enqueue, the bridge gate launches'

requirements-completed: [STO-04]

coverage:
  - id: D1
    description: 'DownloadQueueClient over the TS queue, markQuitting a no-op'
    requirement: STO-04
    verification:
      - kind: unit
        ref: src/backend/downloads/__tests__/queueClient.test.ts
        status: pass
    human_judgment: false
  - id: D2
    description: 'The manager-deps callers (autoUpdate, macArch recovery, GOG redist import and frame, bridge launch gate) reach the queue through the client, dedupe unchanged'
    requirement: STO-04
    verification:
      - kind: unit
        ref: src/backend/storeManagers/__tests__/createStoreManagers.test.ts
        status: pass
      - kind: unit
        ref: src/backend/storeManagers/gog/mirror/__tests__/oneWayFrames.test.ts
        status: pass
      - kind: unit
        ref: src/backend/storeManagers/gog/router/__tests__/gogRouter.test.ts
        status: pass
      - kind: unit
        ref: src/backend/storeManagers/steam/bridge/__tests__/bridgeLaunchUpdateGate.test.ts
        status: pass
      - kind: unit
        ref: src/backend/macArch/__tests__/recovery.test.ts
        status: pass
    human_judgment: false
  - id: D3
    description: 'A quit marks the queue before anything is killed; a failing mark does not strand the quit'
    requirement: STO-04
    verification:
      - kind: unit
        ref: src/backend/__tests__/quitHandler.test.ts
        status: pass
    human_judgment: false

duration: 5min
completed: 2026-12-17
status: complete
---

# Phase 93 Plan 05: Download queue client and quit order Summary

**One async `DownloadQueueClient` between the manager-side TypeScript callers and the queue, and a quit handler that awaits `markQuitting()` before it tears down or kills anything.**

## Performance

- **Duration:** about 5 min
- **Started:** 2026-12-17T03:24:57Z
- **Completed:** 2026-12-17T03:29:09Z
- **Tasks:** 3

## Accomplishments

- `ManagerDeps.getDownloadQueue` is gone; `grep -rl getDownloadQueue src/backend --include='*.ts'` finds no file.
- On Yes the recorded order is `markQuitting`, `teardownAll`, `killAllTracked`, `killTrackedRust`, `abortAll`. A test holds `markQuitting` pending and asserts nothing has been killed.
- The TS queue itself is untouched; its `markQuitting` is a no-op.

## Task Commits

1. **Task 1: Tracer, the client, its DI field and the GOG redist caller** - `7ff3fc71e7` (feat)
2. **Task 2: The remaining callers through the client** - `6fba86c268` (refactor)
3. **Task 3: Quit marks the queue before it kills anything** - `5754e1d47f` (feat)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing error handling] Rejections from the new async reads**
- **Found during:** Tasks 2 and 3
- **Issue:** `info()` and `isRunning()` can reject once the implementation is a Rust op; unhandled, that would be an unhandled rejection in `autoUpdate` and the redist frame, or a quit that never proceeds.
- **Fix:** `autoUpdate` logs and enqueues nothing, both GOG redist callers catch it in the handler that already catches a refused enqueue, and the quit handler reads a rejection as running. Tests added for autoUpdate, the frame and the quit prompt.
- **Committed in:** `7ff3fc71e7`, `6fba86c268`, `5754e1d47f`

**2. [Rule 3 - Blocking] Task 1 kept both getters**
- `getDownloadQueue` stayed beside `getQueueClient` until Task 2 so Task 1's `codecheck` could pass; this also put `storeManagers/index.ts` and `createStoreManagers.test.ts` in the Task 1 commit.

`runnerSliceRegistration.test.ts` and `appShellFlows.test.ts` were listed in `files_modified` but needed no change.

## Issues Encountered

- A wide scoped jest run (sidecar, gog, steam bridge/router, macArch, downloads, downloadmanager, services, `backend/__tests__`) had 8621 passing and 2 failing: `appRootResolution.test.ts` (positive arm) and `bootstrap.test.ts` (asset-root healthy arm). Both assert that the gitignored runner binaries exist under `public/bin`, which a fresh worktree does not have. Not caused by this plan; not changed.

## Next Phase Readiness

For 93-17 (cutover):
- `createTsQueueClient` is called in two places, both of which the cutover swaps: `queueClientFor` in `sidecar/bootstrap.ts` (managers and quit handler) and `managerDepsFromServices` in `services/managerDeps.ts`.
- These still use `services.downloadQueue` directly and were outside this plan's files; the cutover must flip or re-point them: `installFlowRegistration.ts:209,279` (`addToQueue`), `downloadQueueFlowRegistration.ts` (the queue channels), `appShellFlowRegistration.ts:708` (`initQueue`), `stdinEofRelease.ts:58-59` (`isRunning` + pause), and the deps wiring in `handlers.ts`.

## User Setup Required

None.

## Self-Check: PASSED

- Both created files exist; commits `7ff3fc71e7`, `6fba86c268`, `5754e1d47f` are ancestors of HEAD.
