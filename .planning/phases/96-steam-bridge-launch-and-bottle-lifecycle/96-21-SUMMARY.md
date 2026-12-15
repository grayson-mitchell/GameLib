---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 21
subsystem: steam-bridge
tags: [steam-bridge, deletion, helper, oracle-retirement, di-gates]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "96-17/18/19: no production caller of the TS helper process/spawn/registry/protocol, the C helper's tests on the test-only codec, boot wiring gone"
provides:
  - "the TS native helper's process, spawn, registry and wire-codec files (and four unit tests) deleted; steamLaunchPortComplete DELETED convicts any importer"
  - "helper_protocol and helper_spawn oracles retired to retiredCases; goldens and MANIFESTs kept for the Rust replays"
  - "DI and ceiling gates and bridge_helper.c comments pointing at gamelib-steambridge/src/helper/protocol.rs"
affects: [96-26 (knip cleanup of helperRig.ts exports)]

actuals:
  tokens: 60000
  tasks: 2
  commits: 2
plan_head_before: 012293a8893ca8ab70ad6dbeb03cc46a0182a9da
plan_head_after: ab9aa16aa40a780ce56340ba5024824cbd2b8041
commits: 2

tech-stack:
  added: []
  patterns:
    - "A retired oracle keeps its case ids, floor and golden folder; retiredCases fails if a golden file is missing"

key-files:
  created: []
  modified:
    - src/backend/__tests__/oracle/steamBridgeHelperProtocol.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgeHelperSpawn.oracle.test.ts
    - src/backend/__tests__/steamLaunchPortComplete.test.ts
    - src/backend/storeManagers/steam/bridgeWaitNotice.ts
    - src/backend/testUtils/steamBridgeOracle/helperRig.ts
    - src/backend/__tests__/diPhaseGates.test.ts
    - meta/backendDiCeilings/storeManagers.steam.bridge.json
    - native/steam-bridge/helper/bridge_helper.c
  deleted:
    - src/backend/storeManagers/steam/bridge/helperProcess.ts
    - src/backend/storeManagers/steam/bridge/helperSpawn.ts
    - src/backend/storeManagers/steam/bridge/helperRegistry.ts
    - src/backend/storeManagers/steam/bridge/protocol.ts
    - src/backend/storeManagers/steam/bridge/__tests__/helperProcess.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/helperSpawn.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/helperRegistry.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/protocol.test.ts

key-decisions:
  - "helperRig.ts is kept: steamBridgeOtherSession.oracle.test.ts (96-09, still a live recorder) imports advanceUntilSettled, captureHelperLogs and scrubHelperText from it; only its codec import moved to the test-only steamBridgeHelperWire"
  - "InitFlatErrorCause now lives in bridgeWaitNotice.ts, its one remaining consumer"

requirements-completed: [STM-04]
---

# Phase 96 Plan 21: Delete the TS native helper Summary

**The helper's process, spawn, registry and wire-codec TypeScript are gone, each held by committed goldens (`helper_protocol`, `helper_spawn`, `helper_ready`) that the Rust replays pass, with the port-complete gate convicting any revival.**

## Importer pass (D-03)

Raw `grep -rln` over `src meta` before deleting listed: the four sources and their four tests, the two helper oracles, `helperRig.ts`, `diPhaseGates.test.ts` (a path string in `OWNED_66_3`), `host/openExternal.ts` (a stale comment only), `bridgeWaitNotice.ts` (a real type import of `InitFlatErrorCause` from `./bridge/helperSpawn`), and four `src/backend/protocol` matches (`appRuntime.ts`, `sidecar/bootstrap.ts`, `__tests__/protocol.test.ts`, `sidecar/__tests__/appShellFlows.test.ts`) that are the unrelated app protocol. `removeCopies.test.ts` was not listed (96-17 dropped its mock).

Before deleting: `cargo test -p gamelib-steambridge --test golden_helper_protocol --test golden_helper_spawn --test golden_helper_ready` passed (5, 8, 7 tests).

## Tasks

1. Tracer: `git rm` of the four sources and four tests; the two oracles retired (19 and 35 cases, floors 19 and 35); four `DELETED` entries in `steamLaunchPortComplete.test.ts`. Commit `2f45edd057`.
2. `OWNED_66_3` 13 -> 12, three helper tests out of the bridge ceilings JSON, `bridge_helper.c` comments retargeted. Commit `ab9aa16aa4`.

`git diff -U0` on `bridge_helper.c`, filtered to non-comment lines, is empty (comment-only change).

## Deviations from Plan

**1. [Rule 3 - Blocking] helperRig.ts kept, not deleted.** The plan said it goes with the last oracle that drove it, but `steamBridgeOtherSession.oracle.test.ts` still imports three helpers from it. Deleting it would break that recorder. Its `decodeRequest`/`encodeResponse` import moved from the deleted `bridge/protocol` to `backend/testUtils/steamBridgeHelperWire` (same API). Commit `2f45edd057`. The `<files>` list's deletion of it therefore did not happen; 96-26 owns the knip cleanup of its now-unused exports.

**2. [Rule 3 - Blocking] `InitFlatErrorCause` moved.** `bridgeWaitNotice.ts` imported the type from `./bridge/helperSpawn`; the plan's file list did not name it. The type (one line) is now declared and exported from `bridgeWaitNotice.ts`. Commit `2f45edd057`.

**Pre-existing / out of scope (logged in `deferred-items.md`):** `steamLaunchShimSchedule.test.ts` "every row is named by exactly its usedBy files" fails because 96-20's `launchRig.ts` names `SteamGameHandle` and is not in that row's `usedBy`; `fakeHomeIsolation.test.ts` failed once in the full run and passed alone.

## Verification

- Rust replays: 5 + 8 + 7 passed.
- Jest (port-complete, three retired oracles, OtherSession oracle, codec test, removeCopies, bridgeWaitNotice): 8 suites, 179 tests passed; `diPhaseGates`: 105 passed.
- Full `pnpm exec jest src/backend meta`: 681 suites passed, 2 failed (the two items above); `pnpm codecheck` and `pnpm lint` (exit 0) clean; prettier clean on the edited files (`bridge_helper.c` has no parser).
- `pnpm build:sidecar` and `pnpm smoke:sidecar`: PASS.

## Known Stubs

None.

## Threat Flags

None. No new surface; deletions and comments only.

## Self-Check: PASSED

The four deleted sources are absent; commits `2f45edd057` and `ab9aa16aa4` are on the branch.
