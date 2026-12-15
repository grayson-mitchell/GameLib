---
phase: 95-steam-bridge-install
plan: 22
subsystem: steam-bridge
tags: [steam, bridge, bottle, census, docs, gap-closure]
requires:
  - phase: 95-19
    provides: per-game-only TS resolvers, resolveBridgeBottleName deleted
provides:
  - bridge census never visits a bare GameLibSteamBridge bottle
  - bridge stop refusal no longer claims the bottle is a shared bridge bottle
  - doc comments and the wine-tools test carry no trace of the retired shared bottle or its resolver
  - four inert jest.mock keys for the deleted resolver removed
affects: [95-21]
tech-stack:
  added: []
  patterns: [per-game bridge bottle is the only bridge bottle]
key-files:
  created: []
  modified:
    - meta/bridgeCensus.ts
    - src/backend/storeManagers/steam/bridge/bridgeStopProbe.ts
    - src/backend/storeManagers/steam/gameBridgeLaunch.ts
    - src/backend/storeManagers/steam/library/installRoot.ts
    - src/backend/storeManagers/steam/gameInstallBridge.ts
    - src/backend/storeManagers/steam/bridgeWineTools.ts
    - src/backend/storeManagers/steam/bottle.ts
    - src/frontend/screens/Settings/sections/WinetricksSettings/visibility.ts
    - src/backend/storeManagers/steam/__tests__/bridgeWineTools.test.ts
    - src/backend/storeManagers/steam/bridge/drm/__tests__/drmRestore.test.ts
    - src/backend/storeManagers/steam/bridge/drm/__tests__/drmScanExe.test.ts
    - src/backend/storeManagers/steam/bridge/drm/__tests__/stageDrmBottle.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/originalRestore.test.ts
key-decisions:
  - "No census unit test exists for isBridgeBottleName (meta/__tests__/bridgeCensus.test.ts never touches it, and the predicate is not exported), so the planted bare-name check belongs in the 95-21 gate (rule R2); no census test file was added"
requirements-completed: [STM-03]
status: complete
duration: 20min
completed: 2026-12-08
commits: 3
plan_head_before: a01626b831c9ef53809a46c956b9402318d263ae
plan_head_after: 8ce2acf402129c8ac6fcfc6fbeeaa1a0f78a6a20
actuals:
  tokens: 4500
  tasks: 3
  commits: 3
---

# Phase 95 Plan 22: Wording and inert-reference sweep (G-95-3) Summary

The bridge census, the stop refusal, six doc sites and four test suites no longer treat a bare `GameLibSteamBridge` bottle as a place a title lives or name the deleted `resolveBridgeBottleName`.

## Tasks

1. **Tracer: census and stop refusal** (`1238e182d`). `isBridgeBottleName` now admits only `GameLibSteam` and `GameLibSteamBridge-<appId>`, with its doc naming those two shapes. The else-branch stop log reads "runs in bottle <name>, which is not its own per-game bridge bottle; refusing the bottle-wide wineserver -k (it could kill other games)". The branch stays as a defensive refusal. The tracer verified end-to-end (bridgeBottle suite, the 51 suites under steam/bridge, codecheck, prettier) before expansion.
2. **Doc comments and the wine-tools test** (`7bbb5b198`). Reworded gameBridgeLaunch.ts, installRoot.ts, gameInstallBridge.ts, bridgeWineTools.ts (header now documents `findBridgeInstallBottle(appId) === bridgeBottleNameFor(appId)`), bottle.ts (the constant is the per-game name prefix) and visibility.ts. The wine-tools test is renamed "returns null for a bottle that is not the title's own per-game bottle", seeded with `GameLib-other`, and the "never yields settings for another bottle" fixture uses `GameLibSteamBridge-999`.
3. **Inert mock keys** (`8ce2acf40`). The `resolveBridgeBottleName` key is gone from the `bridgeBottle` mock factory in drmRestore, drmScanExe, stageDrmBottle and originalRestore tests. Each factory is now `() => ({})`, so module resolution is unchanged.

## Deviations from Plan

None. The plan's Task 1 branch for "no census unit test" was taken: no test was added, and the planted-name check for the bare shared bottle belongs in the 95-21 gate.

## Verification

- Suites green: bridgeBottle, bridgeWineTools, bottle, visibility, the four DRM/restore suites, and the 51 suites under steam/bridge.
- `pnpm codecheck` green after each task. `meta/steamLineCeiling.cjs`: PASS (171 files scanned).
- Gates: bare-name census clause 1 to 0; stop-probe claim 1 to 0; retired-layout wording in the five doc files 6 to 0; inert keys 4 to 0. `resolveBridgeBottleName` has no remaining hit under `meta` or `src`.
- prettier clean on every touched path.

## Known Stubs

None.

## Threat Flags

None. T-95-56 mitigated: the census no longer visits a bare shared bottle and stays read-only.

## Self-Check: PASSED

All 13 modified files exist; commits `1238e182d`, `7bbb5b198` and `8ce2acf40` are ancestors of HEAD.
