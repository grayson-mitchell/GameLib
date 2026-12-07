---
phase: 90-steam-services-and-typescript-depot-path
plan: 03
subsystem: steam-services
tags: [schedule-tests, ownership-table, survivors, jest]

requires:
  - phase: 89-steam-library-state
    provides: steamLibShimSchedule.test.ts survivor rows and the D-28 mirror schedule
  - phase: 82-guardrails-hygiene-and-shared-safety-primitives
    provides: 82-STATE-OWNERSHIP.md and the planted-fixture detector discipline (D-05)
provides:
  - steamLibShimSchedule rows re-scheduled to the phase that ports each row's last TS caller (D-07)
  - storeMirrorSchedule and 82-STATE-OWNERSHIP.md agreeing on the four moved persisted cells
  - steamServicesShimSchedule.test.ts, the empty Phase 90 survivor schedule with every detector proven
affects: [90-15, 90-16, 90-17, 90-18, 90-19, 90.1, 90.2, 95, 96, 97]

actuals:
  tokens: 16900
  tasks: 3
  commits: 3

key-files:
  created:
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
  modified:
    - src/backend/__tests__/steamLibShimSchedule.test.ts
    - src/backend/__tests__/storeMirrorSchedule.test.ts
    - .planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-STATE-OWNERSHIP.md

key-decisions:
  - "nativeInstallsInFlight and steamlibSessionNative are scheduled 95, not the planned 90.1 / 90.2: the census found verifyBridge.ts and updateBridge.ts (bridge, 95) joining the in-flight map directly, and the shim is called from the map's set/delete"
  - "startInstallPolling stays 90.2 although the export's own importers are all 90.1: its file also serves games.ts (cancelDelegatedInstall) and gamedetails/dispatch.ts (isDelegatedInstallPolling, porting phase unknown), so the higher candidate is kept"
  - "The three tasks were committed separately (the per-task protocol) rather than as the plan's single commit; every intermediate commit passes the schedule and agreement tests, because the persisted cells moved with the first commit and the in-memory rows with the second"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "No Phase 89 survivor and no 90-scheduled mirror claims a deletion Phase 90 will not perform: only steamlibApplyRefresh keeps deletedBy 90; steamConfigStore reads 96 and the three adoption/update/verdict stores 90.2"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamLibShimSchedule.test.ts and storeMirrorSchedule.test.ts (57 passed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "steamServicesShimSchedule.test.ts exists with both-direction discovery over steam/session/ and RUST_STEAMSVC_* calls, the four shapes, the roadmap-decimal deletedBy rule, a 400-file floor and planted-fixture proofs of each detector; SCHEDULE starts empty"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamServicesShimSchedule.test.ts (27 passed)"
        status: pass
    human_judgment: false

duration: 5min
completed: 2026-12-02
status: complete
plan_head_before: 1bce494714da7d21fb615f00fffa3e4d0d544d40
plan_head_after: 64b901e7cc80d25dde73f380fa4016e53cfaa580
commits: 3
---

# Phase 90 Plan 03: Re-schedule the 89 survivors and open the Phase 90 survivor schedule Summary

**Every Phase 89 survivor row and 90-scheduled store mirror now names the phase that ports its last TS caller (90.1, 90.2, 95, 96 or 97), the ownership table says the same, and the empty `steamServicesShimSchedule` with proven detectors is ready for the shim layer.**

## Performance

- **Duration:** 5 min (03:49 to 03:54 UTC)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 4 changed (1 created, 3 modified)

## Accomplishments

- `storeMirrorSchedule.test.ts`: `steamConfigStore` 90 -> 96 (R2, its consumers end with the bottle helper's), `steam_pending_adoption`, `steam_update_prompt_ack`, `steam_direct_launch_verdict` 90 -> 90.2, with a header amendment dated 2026-12-02. The table parser needed no change: it reads `90.2` with `Number`.
- `steamLibShimSchedule.test.ts`: 23 of the 24 rows that carried `deletedBy: 90` moved; only `steamlibApplyRefresh` keeps 90. The per-group assertions now pin the exact per-row map (re-scheduled 90-03, D-07), the `D30` text became "D-30/D-07: survives because its callers are later-phase TS", and every row comment names the new phase.
- `82-STATE-OWNERSHIP.md`: the four persisted cells, `steam-library-mirror` (97, D-04), `steam-join-tables` (`nativeInstallsInFlight` 95), `steam-oneway-listeners` (90.2), the D-01 note on `steam-install-runtime`, the shim-layer note on the five Phase 90 flip rows, and one dated amendment section with a row per change. `steam-install-runtime:shared-redist-lock` (95, D-09) is untouched.
- `steamServicesShimSchedule.test.ts` (27 tests, `SCHEDULE` empty): `SESSION_DIR`, `SHIM_DIRS`, `CHANNEL_PREFIXES = ['RUST_STEAMSVC_']`, shapes `shim`/`listener`/`survivor`/`relocated`, both-direction discovery, `BACKEND_FILES_FLOOR = 400`, the roadmap-decimal `deletedBy` rule, and planted fixtures for an unscheduled export, a row naming a missing export, a shim with two typed calls, an unwired register helper, a survivor whose `usedBy` is wrong, a relocated row without `from`, and a `deletedBy` of 90.4 (each reports exactly one problem).

## Task Commits

1. **Task 1 (tracer): `steamConfigStore` 96 and three stores 90.2 in the mirror schedule and the ownership table** - `99447da6d`
2. **Task 2: the 89 survivor rows re-scheduled per last caller; in-memory ownership rows amended** - `35945ad43`
3. **Task 3: the empty Phase 90 survivor schedule** - `64b901e7c`

The tracer feedback gate ran as an automated re-run of Task 1's `<verify>` (15 tests, grep and prettier green) before Task 2 began.

## Census versus the planning table

The census read each row's pinned `usedBy` and importers, plus a word search of `src/backend` for the survivors. Every row matched the planning table except:

| Row | Planned | Scheduled | Deciding caller |
| --- | ------- | --------- | --------------- |
| `nativeInstallsInFlight` | 90.1 | 95 | `verifyBridge.ts` and `updateBridge.ts` call `.get/.set/.delete` on it directly (bridge, 95); `games.ts` and `updateLaunchPrompt.ts` (90.2) also read it |
| `steamlibSessionNative` | 90.2 | 95 | called from `TokenedInFlightMap` in `gameSessionState.ts`, whose `set`/`delete` the same two bridge files use |
| `startInstallPolling` | 90.2 | 90.2 (kept; census of the export alone is 90.1) | the export is imported only by `gameInstall`, `gameInstallDepot`, `updateNative`, `resume` (all 90.1), not `games.ts`; the file's other exports serve `games.ts` (90.2) and `gamedetails/dispatch.ts` (porting phase unknown), so the higher candidate stays |

Also noted: `readRunningAppId` has `moveNative.ts` as a caller, which is on no list; the maximum is 90.2 either way. `verifyBridge.ts` is on no list; it is bridge TS and was read as 95. Rows that matched: all the update and Mac arch shims, the resume/uninstall shims, `steamlibApplyEnrichment`, `steamlibReconcile`, the bridge install shims, `startUninstallPolling` (only `gameUninstall.ts`, 90.1), `invokeSteamPoll` (`gameInstallBridge.ts`, 95), `SteamLibraryMirror` (97, kept per D-04 because `bottledSteam.ts` and `bridgeWaitNotice.ts` read the library).

## Decisions Made

See `key-decisions` above.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Correctness] Two rows scheduled differently from the planning table**
- **Found during:** Task 2 (census)
- **Issue:** the plan's must-have names `nativeInstallsInFlight` deleted 90.1 and the table gives `steamlibSessionNative` 90.2, but bridge TS joins the same map directly; scheduling them earlier would make the schedule lie when 90.1 or 90.2 closes, the failure the plan exists to prevent. The plan's own rule (keep the higher candidate and say so) applies.
- **Fix:** both read 95, with the reason in the row comments, the group assertions, the ownership table (`steam-join-tables`) and the amendment section.
- **Files modified:** `steamLibShimSchedule.test.ts`, `82-STATE-OWNERSHIP.md`
- **Commit:** `35945ad43`

**2. [Rule 3 - Process] Three commits instead of one**
- **Found during:** Task 1
- **Issue:** the plan's objective says "in one commit"; the task protocol commits per task.
- **Fix:** the persisted cells moved with the first commit (so the agreement check is green at each commit) and the in-memory rows with the second; no commit leaves a test failing.
- **Commit:** `99447da6d`, `35945ad43`, `64b901e7c`

## Issues Encountered

None. An early shell run failed because zsh expanded `--include=*.ts` unquoted; requoted.

## Known Stubs

`SCHEDULE` in `steamServicesShimSchedule.test.ts` is empty by design (P-01): 90-15 to 90-19 add a row in the commit that creates each survivor. Not a stub of the plan's goal.

## Threat Flags

None. T-90-07 is mitigated (each change cites its last caller and D-07; census differences are listed above) and T-90-08 (planted-fixture proofs plus the 400-file floor).

## Next Phase Readiness

The shim-layer plans (90-15 to 90-19) can add rows to `steamServicesShimSchedule.test.ts` without further machinery. Plans 90.1, 90.2 and 95 should re-check the three census differences above when they plan.

## Self-Check: PASSED

- Files exist: `src/backend/__tests__/steamServicesShimSchedule.test.ts`, the two amended schedule tests, `82-STATE-OWNERSHIP.md`.
- Commits exist on HEAD: `99447da6d`, `35945ad43`, `64b901e7c`.
- `pnpm exec jest` over the three schedule tests: 84 passed; `npx prettier --check` and eslint clean over the three test files.
