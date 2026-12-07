---
phase: quick-261205-cdu
plan: 01
subsystem: downloads
status: complete
tags: [install-stall-watchdog, gog, nile, windows, setup, uac]
requires:
  - "withStallTimeout (260817-dib, 260907-sxp)"
  - "runElevatedStepsWithRetry / askSetupElevationRetry (261129-21q)"
  - "runPostInstallActionsWithRetry / askNileSetupRetry (261203-nwx)"
provides:
  - "whileAwaitingUser and the installAwaitingUser-<appName> event"
  - "withStallTimeout suspension while an install waits on the user"
  - "flushElevatedSetupSteps (GOG) and runNileWindowsPostInstall (Nile)"
affects:
  - "installQueueElement (unchanged; its watchdog now pauses across setup questions)"
tech-stack:
  added: []
  patterns:
    - "A typed per-app backend event pauses a deadline for a wait on a person; no fabricated progress"
key-files:
  created: []
  modified:
    - src/backend/backend_events.ts
    - src/backend/downloadmanager/installStallWatchdog.ts
    - src/backend/storeManagers/gog/setup.ts
    - src/backend/storeManagers/nile/setup.ts
    - src/backend/downloadmanager/__tests__/utils.test.ts
    - src/backend/downloadmanager/__tests__/installStallWatchdog.test.ts
    - src/backend/storeManagers/gog/__tests__/setupFailure.test.ts
    - src/backend/storeManagers/nile/__tests__/setupFailure.test.ts
    - .planning/todos/completed/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md
    - .planning/todos/pending/2026-12-05-gog-setup-permission-notice-lead-live-check.md
decisions:
  - "D-01: fix option (a), a watchdog pause around waits on the user, not (b) moving setup out of the guarded install()"
  - "D-02: a separate typed installAwaitingUser-<appName> event emitted only by whileAwaitingUser; depth-counted, unmatched end ignored, full re-arm after"
  - "D-05: a setup program that hangs inside a paused span is no longer reported as a stall (the old report stopped nothing)"
metrics:
  duration: "~13 min"
  completed: 2026-12-05
actuals:
  tokens: 12800
  tasks: 3
  commits: 5
plan_head_before: 958db299073aaab46ee129d9bdb373473a104b20
plan_head_after: 83eecf648c73b05660d825ca01667f23fffa7a61
---

# Quick 261205-cdu Plan 01: Install stall watchdog pauses while setup waits on the user Summary

The install stall watchdog no longer fails a GOG or Amazon install while its Windows setup waits on a UAC prompt or a `Setup didn't finish` question. `whileAwaitingUser` sends a typed `installAwaitingUser-<appName>` event, and while a wait is open `withStallTimeout` has no timer at all. When the last wait ends, it re-arms the full 8-minute window. No progress is faked.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 RED | 5bab22b30 | test(quick-261205-cdu): a setup question held past the stall window must not fail the install (RED) |
| 1 GREEN | ef9cad392 | feat(quick-261205-cdu): a GOG setup waiting on the user pauses the install stall watchdog |
| 2 RED | 5d5682e1e | test(quick-261205-cdu): pin the stall pause's edges, and Nile's setup question must pause it too (RED) |
| 2 GREEN | 9dc6e9f6c | feat(quick-261205-cdu): an Amazon setup waiting on the user pauses the install stall watchdog |
| 3 | 83eecf648 | docs(quick-261205-cdu): close the stall-watchdog setup-dialog todo and owe its Windows live re-run |

## Test results (before -> after)

- `downloadmanager/__tests__/utils.test.ts`: 54 -> 57 passed (C1-C3)
- `gog/__tests__/setupFailure.test.ts`: 13 -> 16 passed (G1-G3)
- `downloadmanager/__tests__/installStallWatchdog.test.ts`: 15 -> 22 passed (W1-W7)
- `nile/__tests__/setupFailure.test.ts`: 16 -> 19 passed (N1-N3); with `windowsPostInstall.test.ts`, 61 passed
- `installStallWatchdog.test.ts` + `windowsElevation.test.ts`: 39 passed, 0 failed
- Collateral 9 suites: 9 passed, 323 tests, 0 failed
- Greps: every one at its EXPECT value (1/1/1/1/0; 1/1; the four-file list; 0)
- `codecheck`: only the pre-existing AppleWikiInfo TS2722 line (0 other lines)
- eslint: 0 errors (pre-existing warnings only); prettier `--check` clean on every TS path written
- `find-deadcode`: PASS, 308 baselined; `planning-gates`: 12/12

## TDD Gate Compliance

- RED 1 (5bab22b30): C1 and C2 failed on assertions (`settled` expected false, received true: the install settled early). G1-G3 failed with `flushElevatedSetupSteps is not a function`. C3 (the control) passed. Totals: 5 failed, 68 passed. ts-jest did not raise TS2305 for the missing named exports, so the suites compiled and ran per test.
- GREEN 1 (ef9cad392): all of them pass.
- RED 2 (5d5682e1e): N1-N3 failed with `runNileWindowsPostInstall is not a function`. W1-W7 passed against Task 1's mechanism, as the plan expected for edge pins.
- GREEN 2 (9dc6e9f6c): all of them pass.

## Deviations from Plan

1. **[Rule 3 - Blocking] The docs commit was amended once.** `git add` was given the old pending path of the todo, which `git mv` had already staged as a deletion, and git rejected that pathspec. The whole `add` aborted, so the first docs commit (b4a2d251d) held only the pure rename. I staged the Resolution and the live-check edit and amended that commit, which was mine and unpushed, into 83eecf648. Nothing else changed.
2. **Item 8 log wording.** The plan wrote the re-arm line as `after N s waiting on the user`. The implemented log text is `after ${seconds}s` with no space, as the plan's own Task 1 action specifies. Item 8 in the live check therefore reads `after Ns waiting on the user`, so a grep matches the real line.

Otherwise the plan was executed as written.

## Known Stubs

None.

## Self-Check: PASSED

- FOUND: src/backend/downloadmanager/installStallWatchdog.ts (`export async function whileAwaitingUser`)
- FOUND: src/backend/storeManagers/gog/setup.ts (`export async function flushElevatedSetupSteps`)
- FOUND: src/backend/storeManagers/nile/setup.ts (`export async function runNileWindowsPostInstall`)
- FOUND: .planning/todos/completed/2026-12-04-install-stall-watchdog-fails-a-gog-install-while-the-setup-retry-dialog-waits.md (one Resolution heading)
- FOUND commits: 5bab22b30, ef9cad392, 5d5682e1e, 9dc6e9f6c, 83eecf648
