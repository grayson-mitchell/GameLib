---
phase: quick-261211-9uv
plan: 01
subsystem: steam-bridge-engine
tags: [steam, bridge, engine-selection, ledger, stop, launch-deadline]
requires: []
provides:
  - createEngineSessionEnd: once-only selection clear plus ledger stop per bridge launch
  - bridgeLaunchBottles record carries endSession; Stop and the launch deadline run it
affects:
  - src/backend/storeManagers/steam/bridge/bridgeStopProbe.ts
  - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
key-files:
  created:
    - src/backend/storeManagers/steam/bridge/__tests__/bridgeSessionEnd.test.ts
  modified:
    - src/backend/storeManagers/steam/engine/engineSync.ts
    - src/backend/storeManagers/steam/gameSessionState.ts
    - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts
    - src/backend/storeManagers/steam/bridge/bridgeStopProbe.ts
    - src/backend/storeManagers/steam/bridge/bridgeLaunchNotices.ts
    - src/backend/storeManagers/steam/__tests__/engineSync.test.ts
    - .planning/phases/87-engine-wine-and-tools/87-HUMAN-UAT.md
    - .planning/todos/completed/2026-11-24-phase-87-owed-live-checks-56b-56c-not-run.md
decisions:
  - The launch record carries an endSession callback (not a direct clear in stopBridgeSession), so Stop, the monitor, the wine promise, the catch and the deadline share one memoised end per launch.
  - A shared-bottle or refused per-game stop does not end the session; the game still runs on that engine.
metrics:
  tasks: 3
  completed: 2026-12-11
status: complete
actuals:
  tasks: 3
  commits: 3
plan_head_before: 1a9c98e22e8f81f9de1a0c51dd9f4f97bb29589e
plan_head_after: 535ec1466b80c983095b165f9f68edf6ea4f0885
---

# Phase quick-261211-9uv Plan 01: Bridge Stop clears the engine selection Summary

A Stop of a bridge-launched Steam game now ends that launch's engine session (selection clear in the view and Rust, ledger mark-stopped), exactly once per launch, and the launch deadline and every other launch end path go through the same once-only end.

## What changed

- `createEngineSessionEnd(rust, bottle, key)` in `engine/engineSync.ts`: a memoised promise over `dropEngineSelection` and `recordGameStopped`. The view entry is emptied synchronously on the first call; later calls send nothing, so a late end of launch A cannot clear launch B's selection.
- `gameSessionState.ts`: the `bridgeLaunchBottles` record gained an optional `endSession`.
- `gameBridgeWineLaunch.ts`: each launch builds its end (`relogOnce` plus the engine-session end) and stores it on the record. The monitor's `onStopped`, the wine promise resolve and reject, the catch (which awaits the engine end only, keeping its no-relog behaviour) and the deadline arm all use it. The local `clearEngineSelection` and `markGameStopped` closures are gone.
- `bridgeStopProbe.ts`: after the helper and monitor stop, `stopBridgeSession` awaits `endSession` when the game ended (per-game bottle answered `stopped` or `absent`). Shared-bottle and `refused` stops leave the selection and ledger entry in place. The no-record branch carries a comment on why it ends no session (grep confirmed `setSteamEngineSelection` has one non-test caller, `selectLaunchEngine`).
- `bridgeLaunchNotices.ts`: `onBridgeLaunchDeadline` takes `endSession` as a fourth parameter and awaits it, so the deadline now marks the ledger stopped too.
- Tests: a `createEngineSessionEnd` describe in `engineSync.test.ts`; new `bridgeSessionEnd.test.ts` (6 Stop cases, 2 deadline cases).
- 87-HUMAN-UAT.md: items 5 to 8 (56b-1 issue, 56b-2 / 56b-3 / 56c-3 pass), Summary 8 / 5 / 3, and the todo moved to `completed/` with a Resolution.

## Commits

- `2d4b4290af` fix(quick-261211-9uv): a Stop of a bridge-launched game ends its engine session
- `937291a3d3` fix(quick-261211-9uv): every end of a bridge launch, the deadline included, ends its engine session once
- `535ec1466b` docs(quick-261211-9uv): record Phase 87 owed checks and close their todo (UAT file plus the todo rename)

## Verification

- jest: engineSync, bridgeSessionEnd, bridgeBottleSettle, bridgeExitedBeforeStart, bridgeServerWatch, steamRouter and both shim-schedule suites: 8 suites, 170 tests pass, with no edit to either shim-schedule list.
- `pnpm codecheck` clean, scoped eslint clean, scoped prettier check clean on the code paths. The UAT parser check reads item 5 as the one outstanding `issue`, with no parse gap.
- RED was seen for the Task 1 tests before the implementation. The two deadline tests were written after the deadline code and were not run red.
- `pnpm lint` ceilings: see the final report (the run was slow).

## Deviations from Plan

None to the code design. Two small notes:
- The UAT `updated:` stamp is the machine's UTC clock (2026-12-10T18:28:15Z), which reads earlier than the 2026-12-11 run date the section records.
- The first `sed`/prettier attempts in this session failed from a zsh word-splitting slip (an unquoted path variable); no file was affected.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

- Commits 2d4b4290af, 937291a3d3, 535ec1466b exist on main.
- bridgeSessionEnd.test.ts and this SUMMARY exist.
