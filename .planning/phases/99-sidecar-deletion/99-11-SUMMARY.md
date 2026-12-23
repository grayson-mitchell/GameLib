---
phase: 99-sidecar-deletion
plan: 11
subsystem: testing
tags: [jest, meta, steam-bridge, clang, fake-home]

requires:
  - phase: 99-sidecar-deletion
    provides: '99-05: fakeHomeProfile, censusFloor, infoPortGate and the fakeHomeIsolation gate in meta/'
provides:
  - The eight native Steam helper test suites and their three C harnesses in the Meta project
  - The test-only helper wire codec in meta/testUtils
affects: [99-07, 99-13, 99-15]

actuals:
  tokens: 3463
  tasks: 2
  commits: 2
plan_head_before: 7b98621a5da79b455a74fbf4636e3cd35a1114aa
plan_head_after: 4d26a5e5f83a0123f929883d9657f2e9f004a5f5

tech-stack:
  added: []
  patterns:
    - 'Native helper tests live in meta/__tests__/steamHelpers/, repository root three levels up'

key-files:
  created:
    - meta/testUtils/steamBridgeHelperWire.ts
    - meta/testUtils/__tests__/steamBridgeHelperWire.test.ts
    - meta/__tests__/steamHelpers/helperIntegration.test.ts
    - meta/__tests__/steamHelpers/helperNetHarness.test.ts
    - meta/__tests__/steamHelpers/cbqueue.test.ts
    - meta/__tests__/steamHelpers/installAppHarness.test.ts
    - meta/__tests__/steamHelpers/steamAppStateHelper.test.ts
    - meta/__tests__/steamHelpers/steamInstallAppHelper.test.ts
    - meta/__tests__/steamHelpers/steamPlayingSessionHelper.test.ts
    - meta/__tests__/steamHelpers/fixtures/installapp_harness.c
    - meta/__tests__/steamHelpers/fixtures/cbqueue_harness.c
    - meta/__tests__/steamHelpers/fixtures/net_harness_driver.c
  modified:
    - meta/__tests__/gen_vtables.test.ts
    - native/steam-bridge/helper/bridge_helper.c

moved-files:
  - src/backend/testUtils/steamBridgeHelperWire.ts
  - src/backend/testUtils/__tests__/steamBridgeHelperWire.test.ts
  - src/backend/storeManagers/steam/__tests__/installAppHarness.test.ts
  - src/backend/storeManagers/steam/__tests__/steamAppStateHelper.test.ts
  - src/backend/storeManagers/steam/__tests__/steamInstallAppHelper.test.ts
  - src/backend/storeManagers/steam/__tests__/steamPlayingSessionHelper.test.ts
  - src/backend/storeManagers/steam/__tests__/fixtures/installapp_harness.c
  - src/backend/storeManagers/steam/bridge/__tests__/cbqueue.test.ts
  - src/backend/storeManagers/steam/bridge/__tests__/helperIntegration.test.ts
  - src/backend/storeManagers/steam/bridge/__tests__/helperNetHarness.test.ts
  - src/backend/storeManagers/steam/bridge/__tests__/fixtures/cbqueue_harness.c
  - src/backend/storeManagers/steam/bridge/__tests__/fixtures/net_harness_driver.c

key-decisions:
  - 'No re-export left for the codec: nothing in src/ uses it'
  - 'src/backend/storeManagers/steam/__tests__/fixtures/indexed.ts stays for 99-13; the moved tests use meta/__tests__/fixtures/indexed'

requirements-completed: [RET-03]

coverage:
  - id: D1
    description: 'The wire codec and the compiled-helper integration suite run from the Meta project, held to the goldens'
    requirement: RET-03
    verification:
      - kind: integration
        ref: 'pnpm exec jest --selectProjects Meta --testPathPattern "steamBridgeHelperWire|helperIntegration|gen_vtables"'
        status: pass
    human_judgment: false
  - id: D2
    description: 'The six smaller helper tests and their C harnesses run from the Meta project with equal passed counts'
    requirement: RET-03
    verification:
      - kind: integration
        ref: 'pnpm exec jest --selectProjects Meta --testPathPattern "steamHelpers|fakeHomeIsolation"'
        status: pass
    human_judgment: false
  - id: D3
    description: 'The home-isolation gate covers the new folder'
    verification:
      - kind: unit
        ref: 'meta/__tests__/fakeHomeIsolation.test.ts (planted HOME in installAppHarness.test.ts turns it red)'
        status: pass
    human_judgment: false

duration: 30min
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 11: Native Steam helper tests to meta Summary

**The eight suites that compile and drive the real Steam bridge helper, and their three C harnesses, now run from the Meta jest project with passed counts equal to the baseline and no skips.**

## Performance

- **Duration:** about 30 min
- **Started:** 2026-12-23T09:07:59Z
- **Completed:** 2026-12-23T09:37:26Z
- **Tasks:** 2
- **Files:** 12 moved, 2 edited in place

## Task Commits

1. **Task 1: wire codec and integration suite** - `273985a080` (refactor)
2. **Task 2: six smaller helper tests and C harnesses** - `4d26a5e5f8` (refactor)

## Verification

Passed cases per moved file, on macOS arm64. No case was skipped before or after.

| Moved file | Baseline | After |
| --- | --- | --- |
| steamBridgeHelperWire.test.ts | 23 | 23 |
| helperIntegration.test.ts | 67 | 67 |
| helperNetHarness.test.ts | 34 | 34 |
| cbqueue.test.ts | 83 | 83 |
| installAppHarness.test.ts | 23 | 23 |
| steamAppStateHelper.test.ts | 7 | 7 |
| steamInstallAppHelper.test.ts | 36 | 36 |
| steamPlayingSessionHelper.test.ts | 16 | 16 |

- Task 1 pattern: 3 suites, 486 passed (includes gen_vtables, 396).
- Task 2 pattern: 8 suites, 273 passed (includes fakeHomeIsolation, 7).
- `pnpm codecheck` exit 0; eslint over the moved files exit 0; prettier check clean.
- `sidecarBackendAbsent` 10 passed. Its allow list still names the old codec path, which it permits; 99-15 replaces the list.
- `git grep -n steamBridgeHelperWire -- src` prints nothing.
- The 13 files left in `steam/bridge/__tests__` are all named by 99-07.
- Planted `HOME` in `installAppHarness.test.ts`: `fakeHomeIsolation` failed naming that file, and passed again after the restore.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Race in the REPORT_VERSION case**
- **Found during:** Task 2 (the 8-suite run)
- **Issue:** `helperIntegration.test.ts` failed once: the NOVER line of the valid report arrived on stderr after its socket reply, so it fell inside the slice that must hold no NOVER line. The case was unchanged by the move.
- **Fix:** Wait for that line, and assert it, before marking where the malformed frames start.
- **Verification:** The file alone passed 67/67 three times before the fix; the 8-suite run passed after it.
- **Committed in:** 4d26a5e5f8

**2. [Rule 3 - Stale reference] Path comment in bridge_helper.c**
- **Found during:** Task 1
- **Issue:** The header comment named the codec's old `src/backend` path. The file is not in the plan's `files_modified`.
- **Fix:** Changed that one path in the comment.
- **Committed in:** 273985a080

---

**Total deviations:** 2 auto-fixed (1 bug, 1 stale reference).
**Impact on plan:** Test and comment changes only; no production behaviour changed.

### Not done, or different from the plan text

- `graphify update .` was not run: the worktree has no `graphify-out/`. Run it in the main checkout after the merge.
- The codec's header names test files by bare name only, so it needed no edit.
- The plan says 66 cases for the integration suite; the baseline and the runs show 67.

## Issues Encountered

None beyond the deviations above.

## Next Phase Readiness

99-13 can remove the backend `fixtures/indexed.ts` once 99-07's consumer is gone. No blockers.

---
*Phase: 99-sidecar-deletion*
*Completed: 2026-12-23*

## Self-Check: PASSED (12 moved files present, both task commits on HEAD)
