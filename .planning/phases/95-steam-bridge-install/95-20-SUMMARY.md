---
phase: 95-steam-bridge-install
plan: 20
subsystem: steam-bridge
tags: [steam, bridge, bottle, uninstall, gap-closure]
requires:
  - phase: 95-19
    provides: per-game-only TS resolution and crossoverBottlesRoot(paths)
provides:
  - uninstallBridgeGame removes only the title's own per-game bridge bottle
  - removeSteamInstallCopy's bottle step runs only for this app's own per-game bottle name
  - the per-game removal guard no longer lists the shared bottle; Bottles root from crossoverBottlesRoot
affects: [95-21, 95-22]
tech-stack:
  added: []
  patterns: [per-game bridge bottle is the only bridge bottle]
key-files:
  created: []
  modified:
    - src/backend/storeManagers/steam/uninstallBridge.ts
    - src/backend/storeManagers/steam/bridgeInstallState.ts
    - src/backend/storeManagers/steam/mirror/libraryShims.ts
    - src/backend/storeManagers/steam/mirror/__tests__/libraryShims.test.ts
    - src/backend/storeManagers/steam/__tests__/bridgeRemovalSafety.test.ts
    - src/backend/__tests__/steamLibShimSchedule.test.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/storeManagers/steam/library/acfState.ts
    - src/backend/storeManagers/steam/__tests__/removeCopies.test.ts
    - src/backend/storeManagers/steam/bridgeBottleLifecycle.ts
    - src/backend/storeManagers/steam/__tests__/bridgeBottleLifecycle.test.ts
key-decisions:
  - "A non-numeric appId in uninstallBridgeGame is now a typed failure (removePerGameBridgeBottle's name guard answers status error, so failUninstall runs), where getBridgeBottleSettings used to throw"
  - "The RUST_STEAMLIB_BRIDGE_UNINSTALLED channel constant stays; 95-21 retires the channel itself"
requirements-completed: [STM-03]
status: complete
duration: 25min
completed: 2026-12-08
commits: 2
plan_head_before: cb0de7b2b895607a18e5592f40c9c34e83bd73c5
plan_head_after: 3c0f35cbd2b203652d81674baf28b34fb6afeb34
actuals:
  tokens: 30000
  tasks: 2
  commits: 2
---

# Phase 95 Plan 20: TS consumer half of G-95-3 Summary

Bridge uninstall and copy removal now act only on per-game bridge bottles, and the code only the retired shared bottle reached is deleted.

## Task 1 (tracer): uninstall routes only to the per-game bottle (9a9a320fe)

- `uninstallBridgeGame` keeps only the `removePerGameBridgeBottle` call with its refused, error and removed handling, then `pollUninstallOnce`. The launch-exe resolve, install-root guard and manifest rm are gone with their imports.
- Bad appId behaviour: it used to throw out of `getBridgeBottleSettings`. It is now a typed failure: `removePerGameBridgeBottle`'s name guard answers `status: 'error'`, which runs `failUninstall` with "Failed to remove bridge bottle: ...".
- Deleted `markBridgeGameUninstalled` (bridgeInstallState.ts), `steamlibBridgeUninstalled` (mirror/libraryShims.ts), its test case, and its row in steamLibShimSchedule.test.ts. The `parseResolveLaunchExeReply.usedBy` entry for uninstallBridge.ts and the five-to-four comment are corrected in steamServicesShimSchedule.test.ts.
- bridgeRemovalSafety.test.ts: the five-test shared-bottle describe is replaced by one inverse test (a manifest and install left in the shared bottle survive an uninstall, the guard is never asked about the shared dir, the uninstall completes through the poll). The harness's now-unused launch-exe channel answer was removed.

## Task 2: copy removal and the guard stop naming the shared bottle (3c0f35cbd)

- acfState.ts: the shared-name skip became `res.bridgeBottle !== bridgeBottleNameFor(appId)`, importing `bridgeBottleNameFor` from `../bridgeBottle`.
- removeCopies.test.ts: the `../bridgeBottle` factory provides a `bridgeBottleNameFor` stand-in; the stale resolver key, its `requireMock` type entry and the comment naming it are gone. `LEGACY_BOTTLE` became the "bridgeBottle Rust names that is not this app's own per-game bottle" case (`GameLibSteamBridge-999` for app 206040).
- bridgeBottleLifecycle.ts: the `forbidden` set drops the shared-bottle entry; both `dirname(getBottleDir(..., DEFAULT_BRIDGE_BOTTLE_NAME))` idioms are `crossoverBottlesRoot(deps.paths)`; the two docs are rewritten. `DEFAULT_BRIDGE_BOTTLE_NAME` is no longer imported there.
- bridgeBottleLifecycle.test.ts: `provisionBridgeBottle` cases use a per-game name (`GameLibSteamBridge-206040`); the negative case is renamed to say the bare-prefix bottle dir.

## Deviations from Plan

**1. [Rule 1 - Bug] RED did not fail for the Task 1 inverse test.** The plan says the new test fails against the old code. After 95-19 the shared-bottle branch is already unreachable (the bottle name is always per-game), so the old code ran the per-game path and the test passed. It is therefore a characterization pin that guards the deleted branch against reintroduction, not a RED-to-GREEN test. The behavioural change is real but invisible to a black-box test. The removeCopies test for Task 2 does exercise a changed condition.

**2. [Rule 1 - Bug] Unused import after the test rewrite.** `RemovalRefusalPayload` in bridgeRemovalSafety.test.ts became unused, which is a lint error. Removed in the Task 2 commit (3c0f35cbd).

**3. [Rule 3] `../bottle` factory key kept.** removeCopies.test.ts keeps `DEFAULT_BRIDGE_BOTTLE_NAME` in its `../bottle` mock; other imported modules still read it. Only the comment was reworded.

## Verification

- jest: bridgeRemovalSafety, libraryShims, steamLibShimSchedule, steamServicesShimSchedule, steamLaunchShimSchedule, steamRouter, removeCopies, bridgeBottleLifecycle suites pass; `pnpm codecheck` clean; `pnpm lint` 0 errors; prettier clean on all touched paths.
- knip ratchet: no finding in this plan's files. The `crossoverBottlesRoot` unused-export finding left by 95-19 is cleared now that bridgeBottleLifecycle.ts consumes it. The seven pre-existing findings remain (not this plan's).
- Gates: acfState.ts and lifecycle non-comment `DEFAULT_BRIDGE_BOTTLE_NAME` count 0; removeCopies.test.ts resolver count 0; `markBridgeGameUninstalled|steamlibBridgeUninstalled` in src 0.

## Known Stubs

None.

## Threat Flags

None. T-95-52 and T-95-53 are mitigated as planned.

## Self-Check: PASSED

Commits 9a9a320fe and 3c0f35cbd exist on the branch; all modified files are present.
