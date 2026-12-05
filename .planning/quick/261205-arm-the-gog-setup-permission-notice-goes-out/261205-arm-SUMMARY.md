---
phase: quick-261205-arm
plan: 01
status: complete
subsystem: gog-install
tags: [gog, windows, uac, notification, sidecar-exit-contract]
requires: []
provides:
  - SETUP_PERMISSION_NOTICE_LEAD_MS (3000 ms) and waitForPermissionNotice on the injected boot clock
  - announceSetupElevation returning whether the notice went out
affects:
  - src/backend/storeManagers/gog/setup.ts runGogSetup elevated flush
tech-stack:
  added: []
  patterns:
    - bounded wait on deps.clock with no timer options (boot clock unrefs it), driven by createFakeClock in tests
key-files:
  created:
    - .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md
  modified:
    - src/backend/storeManagers/gog/setup.ts
    - src/backend/storeManagers/gog/__tests__/setupFailure.test.ts
    - src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts
    - .planning/todos/completed/2026-12-04-gog-setup-permission-notice-goes-out-the-same-second-as-the-uac-prompt.md (moved from pending/)
decisions:
  - "D-01: option (a), a bounded wait between the notice and the first elevated spawn; (b) buys milliseconds, an earlier send announces prompts that may not come"
  - "D-02: the wait runs on deps.clock with no options, so the boot clock unrefs it and a quit during the wait raises no prompt"
  - "D-03: the lead is 3000 ms, a judgment the Windows live check confirms or retunes; tests bound it at <= 5000 ms"
  - "D-04: the gap belongs to the notice; a throwing notice gets no wait, and Try again (inside the retrying runner) gets neither"
  - "D-05: the source todo is closed and the live observation is filed as its own windows/live-gate todo"
metrics:
  duration: ~35 min
  completed: 2026-12-05
estimate:
  tokens: 40000
  tasks: 2
actuals:
  tokens: 3600
  tasks: 2
  commits: 3
plan_head_before: a23d637b7f0e2cad335f7a7273a475d1be712099
plan_head_after: c40e730e993b36154704cf7ce57009ea7f4d9033
---

# Phase quick-261205-arm Plan 01: GOG setup permission notice lead Summary

On Windows, GOG setup now waits a bounded 3 s on the unref'd boot clock between the `Windows will ask for permission`
notice and the first elevated spawn, so the banner has time on screen before UAC dims the desktop. A notice that
throws gets no wait, and Try again gets no second notice and no second wait.

## What changed

- `src/backend/storeManagers/gog/setup.ts`:
  - `SetupDeps` picks `'clock'`. No caller changes, because `GOGManagerDeps = ManagerDeps` already carries it.
  - `export const SETUP_PERMISSION_NOTICE_LEAD_MS = 3_000`, with a D-03 doc comment.
  - `export function waitForPermissionNotice(deps)` resolves through
    `deps.clock.setTimeout(resolve, SETUP_PERMISSION_NOTICE_LEAD_MS)` with no options.
  - `announceSetupElevation` returns `boolean`: `true` once `notify()` returns, `false` from its catch.
  - `runGogSetup`'s finally now runs `if (announceSetupElevation(deps, gameInfo.title)) { await waitForPermissionNotice(deps) }`
    immediately before the unchanged `runElevatedStepsWithRetry`.
- Tests (tagged `261205-arm`):
  - `setupFailure.test.ts` (CI-run) covers the return values, the wait resolving only after the lead on one timer with
    no keep-alive reason, and the 0 < lead <= 5000 bound.
  - `setupElevation.win32.test.ts` adds a recording clock that pushes `gap:<ms>` into the ordered events. It covers:
    - notice, gap, spawn for both the batched and the single-step case;
    - notice, gap, spawn, spawn on Try again;
    - a held-gap case where the spawn waits for the lead;
    - a throwing notice, which gets a spawn only.
    - `GOGGame.install`'s deps gain the auto-firing clock.

## Commits

| Task | Commit      | Message                                                                                                     |
| ---- | ----------- | ----------------------------------------------------------------------------------------------------------- |
| 1    | `4942cd8b4` | test(quick-261205-arm): the first GOG setup prompt waits for the permission notice's lead (RED)              |
| 1    | `fb27c808a` | fix(quick-261205-arm): the first GOG setup prompt waits 3 s after the permission notice, on the unref'd boot clock |
| 2    | `c40e730e9` | docs(quick-261205-arm): close the permission-notice timing todo and file its Windows live check            |

## Verification

- RED: 8 failed and 10 passed across the two test files. The throwing-notice case passes vacuously before the change,
  since there is no wait to skip.
- `setupFailure.test.ts`: 9 passed (7 at HEAD).
- `setupFailure`, `setupElevation.win32`, `setup.engine` and `windowsElevation`: 4 suites, 52 passed (48 at HEAD).
- All 14 files in `gog/__tests__/`: 184 passed and 3 failed, run twice after the flake fix. The 3 failures are the
  pre-existing `gogImportGame` `GOGGame.launch: comet on the process runner` cases.
- Grep gates on `setup.ts` with comments stripped:
  - the wait line: 1;
  - the gate `if (announceSetupElevation(...))`: 1;
  - a bare global `setTimeout(`: 0;
  - `| 'clock'`: 1.
- eslint exited 0 on the three files, with 0 errors and 11 warnings (the same as HEAD). `npx prettier --check` passes
  on the three files.
- `pnpm -s find-deadcode`: PASS, 308 baselined.
- Task 2 automated checks all pass. `pnpm -s planning-gates`: 12/12.
- `pnpm -s codecheck` exited 2 because of one TS2722 error in
  `src/frontend/screens/Game/GamePage/components/__tests__/AppleWikiInfo.bridgeRouteRefetch.test.tsx:262`. That error
  is already in HEAD: quick 261205-9sp committed it in `8661743a0`. It is out of scope and was not touched (see
  Deferred Issues). No other type errors.
- The win32 cases ran on this Windows machine. CI is ubuntu and skips them.

## TDD Gate Compliance

- RED: commit `4942cd8b4`. The new and changed cases failed because the exports were missing and there was no gap in
  the order.
- GREEN: commit `fb27c808a`. All the target cases pass.
- REFACTOR: none needed.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The held-gap win32 case flaked under a loaded full-directory run**
- **Found during:** Task 1 GREEN, while running the third `<automated>` line.
- **Issue:** the plan polled up to 500 `setImmediate` turns until the fake clock had a pending timer. On the
  full-directory run with parallel workers, those turns ran out while setup's threadpool file reads were still
  pending. One run out of three failed.
- **Fix:** `recordingClock` now also returns an `armed` promise that resolves when the first timer is set, and the
  held case does `await armed` (bounded by jest's own timeout) instead of counting turns. The short
  `turnsUntil(..., 20)` stays for the "still no spawn at lead - 1" check.
- **Files modified:** `src/backend/storeManagers/gog/__tests__/setupElevation.win32.test.ts`
- **Commit:** `fb27c808a`. The plan allows a GREEN-step test adjustment in the GREEN commit.

## Deferred Issues

- `pnpm codecheck` fails at HEAD on `AppleWikiInfo.bridgeRouteRefetch.test.tsx(262,17)` TS2722 (`Cannot invoke an
  object which is possibly 'undefined'`). Quick 261205-9sp introduced it in `8661743a0`. It is unrelated to this task
  and was not fixed here.

## Threat model

- T-261205-arm-01: the elevated steps, the single prompt, the decoded `-EncodedCommand` lines and the byte-identical
  Try-again args are unchanged. The existing win32 assertions pass.
- T-261205-arm-02: the wait's timer has no keep-alive reason, which the CI-run test asserts. The lead is a constant of
  5000 ms or less, which is tested. There is no bare global timer, which is grep-gated.
- No new threat surface.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: `src/backend/storeManagers/gog/setup.ts`, both test files, the completed todo and the new live-check todo.
- FOUND: commits `4942cd8b4`, `fb27c808a` and `c40e730e9` in `git log`.
