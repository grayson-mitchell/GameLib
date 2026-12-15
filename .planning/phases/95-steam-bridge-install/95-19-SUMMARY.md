---
phase: 95-steam-bridge-install
plan: 19
subsystem: steam-bridge
tags: [steam, bridge, bottle, crossover, gap-closure]
requires:
  - phase: 95-17
    provides: Rust find_bridge_install_bottle per-game only (the TS side mirrors it)
provides:
  - TS findBridgeInstallBottle answers the per-game bottle only
  - listReadyBridgeBottleNames lists per-game bottles only
  - crossoverBottlesRoot(paths), the one Bottles-directory helper
affects: [95-20, 95-21, 95-22]
tech-stack:
  added: []
  patterns: [per-game bridge bottle is the only bridge bottle; attribution by bridgeBottleNameFor]
key-files:
  created: []
  modified:
    - src/backend/storeManagers/steam/bridgeBottle.ts
    - src/backend/storeManagers/steam/library/installedMap.ts
    - src/backend/storeManagers/steam/__tests__/bridgeBottle.test.ts
    - src/backend/storeManagers/steam/__tests__/library.installedMap.test.ts
    - src/backend/storeManagers/steam/__tests__/library.test.ts
    - src/backend/storeManagers/steam/__tests__/library.macArch.test.ts
    - src/backend/storeManagers/steam/__tests__/library.installRoot.test.ts
    - src/backend/storeManagers/steam/session/__tests__/refreshShim.test.ts
    - src/backend/storeManagers/steam/mirror/__tests__/libraryShims.refresh.test.ts
key-decisions:
  - "resolveBridgeBottleName deleted outright, no alias: with the fallback gone it was the identity of bridgeBottleNameFor"
  - "crossoverBottlesRoot lives in bridgeBottle.ts, not enginewine/twin.ts, to avoid the engineWineShimSchedule export-discovery trap"
requirements-completed: [STM-03]
status: complete
duration: 25min
completed: 2026-12-08
commits: 2
plan_head_before: e1c265e7e2728837a85d06b72a207d4ae1a0f4b1
plan_head_after: cb0947855b6b780a94a071c8c8aff0caac3bfde1
actuals:
  tokens: 14000
  tasks: 2
  commits: 2
---

# Phase 95 Plan 19: TS resolver half of G-95-3 Summary

The TypeScript bridge-bottle resolvers answer only the per-game bottle: `findBridgeInstallBottle` no longer falls back to the shared `GameLibSteamBridge` bottle, `listReadyBridgeBottleNames` never lists it, the installed map attributes manifests by `bridgeBottleNameFor`, and `resolveBridgeBottleName` is deleted.

## Tasks

1. **Task 1 (tracer)** `1030fb95e`: removed the shared-bottle branch of `findBridgeInstallBottle`, rewrote its JSDoc and the D-B banner. RED first: the "falls back to the legacy bottle" test became "never answers the shared bottle", and it failed on the old code (received `GameLibSteamBridge`). The callers (gameMaintenance, bridgeWineTools, steamEngineDeps, uninstallBridge, the uninstall route) inherit the answer unedited.
2. **Task 2** `cb0947855`: deleted `resolveBridgeBottleName`; `stockBridgeBottleSettings` and `fallbackBridgeBottleSettings` call `bridgeBottleNameFor` and keep the throw on null; added `crossoverBottlesRoot`; `listReadyBridgeBottleNames` returns only sorted ready per-game names; `installedMap.ts` attributes with `bridgeBottleNameFor(String(appid))`. Tests re-expected: resolver describe deleted with its intents moved into `getBridgeBottleSettings` (per-game name regardless of readiness, non-numeric throws, shared bottle holding the manifest changes nothing); the `listReadyBridgeBottleNames` case seeds the shared bottle ready and expects it absent; installedMap attribution tests use per-game naming, and a manifest in a non-own bottle is never attributed; three library suites swap their factory key for a `bridgeBottleNameFor` stand-in; the two refresh suites' `listReady` mocks answer per-game names.

Verification: all 12 named jest suites (211 tests, including the unedited DRM, restore and removeCopies suites), `pnpm codecheck` and `prettier --check` are clean. The three negative gates read 0: `DEFAULT_BRIDGE_BOTTLE_NAME` in the `findBridgeInstallBottle` and `listReadyBridgeBottleNames` bodies, production code lines naming the resolver (comments excluded), and mentions in the five dependent suites.

## Deviations from Plan

**1. [Rule 3 - Blocking] Two resolver tests removed in Task 1 instead of Task 2.** The plan has Task 2 delete the whole `resolveBridgeBottleName` describe, but two of its tests ("falls back to the legacy bridge bottle..." and "WR-09: a ready but manifest-less per-game bottle loses to a legacy bottle...") assert the shared-bottle-wins premise, which the Task 1 change breaks, and Task 1's verify requires green. Both are on the plan's list of legacy-only cases to remove, so they were deleted in Task 1 (`1030fb95e`) and the rest of the describe in Task 2.

**2. Test seed adjustments.** `library.installedMap.test.ts`'s `BRIDGE_BOTTLE_STEAMAPPS_ROOT` now points at the `GameLibSteamBridge-206040` bottle, and a `SHARED_BRIDGE_BOTTLE_STEAMAPPS_ROOT` constant holds the shared-named bottle used by the "never attributed" case. `refreshShim.test.ts` uses `GameLibSteamBridge-77` as the manifest-holding bottle. Assertion intent is unchanged.

## Known Stubs

None.

## Threat Flags

None. T-95-51 is mitigated: the fallback, the listing entry and the resolver alias are deleted, with inverse tests pinning both.

## Left for later plans

Comment mentions and inert mock keys (95-22; removeCopies.test.ts by 95-20), re-pointing bridgeBottleLifecycle.ts to `crossoverBottlesRoot` (95-20), the whole-tree gate (95-21).

## Self-Check: PASSED

Both commits (`1030fb95e`, `cb0947855`) are ancestors of HEAD; all nine modified files exist.
