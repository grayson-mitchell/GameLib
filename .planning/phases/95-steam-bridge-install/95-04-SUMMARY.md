---
phase: 95-steam-bridge-install
plan: 04
subsystem: steam-bridge
tags: [deletion-gate, schedule-rows, port-complete, rust-spawn-contract, d-05, d-06]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-01 steambridge tracer crate and CLI manifests, the session shim files
provides:
  - steamBridgeInstallPortComplete.test.ts, the Phase 95 deletion gate scaffold (DELETED and FORBIDDEN empty until 95-13 to 95-15) with CRATE_FORBIDDEN source rules over gamelib-steambridge/src
  - the 29 deletedBy 95 schedule rows rescheduled (23 to 95.1/95.2/95.3, six by D-06); no row or pinned map entry says 95
  - RouterBranch.deletedBy widened to 95.1 | 95.2 | 95.3 | 96 | 97
affects: [95-05, 95-13, 95-14, 95-15]

actuals:
  tokens: 9250
  tasks: 2
  commits: 2
plan_head_before: f1135a090e50262ce8789b1b6d55f75941019396
plan_head_after: ce1f049659a4f4faabc21355f35f318faf608620

tech-stack:
  added: []
  patterns:
    - "Gate scaffold with live scan floor, planted empty walk and planted-list detector tests while the real DELETED and FORBIDDEN lists are empty: the planted cases run against planted lists passed to findHits, so the detector is proven before any real entry exists"
    - "Crate source rules: no bare process spawn, libc::kill, PR_SET_PDEATHSIG or remove_dir_all in gamelib-steambridge/src, comments stripped, each rule proven by a planted case"

key-files:
  created:
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
  modified:
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/steamLaunchShimSchedule.test.ts
    - src/backend/__tests__/steamLibShimSchedule.test.ts
    - src/backend/__tests__/steamLibPortComplete.test.ts

key-decisions:
  - "nativeInstallsInFlight and steamlibSessionNative go to 101, not the 98 the plan's table gave: the raw importer pass found libraryShims.ts's reconcile helper (steamlibReconcile, 101) still reading the member (D-06: never retire early)"
  - "No GOLDEN constant yet in the gate: the crate's golden families do not exist on disk, so a KEPT row for a manifest would fail; the plan that records a family adds its MANIFEST.json to KEPT"
  - "The 'in 95..97' router-branch check is the RouterBranch type, not a numeric comparison in code; widening the union is the whole change"

requirements-completed: []

duration: 30 min
completed: 2026-12-08
---

# Phase 95 Plan 04: Phase 95 deletion gate and schedule reschedule Summary

**The Phase 95 port-complete gate exists with a live scan floor, a planted empty walk and Rust spawn/removal source rules on the new crate, and no schedule row says `deletedBy: 95`: 23 rows name 95.1, 95.2 or 95.3 and six name their last live caller's phase.**

## Accomplishments

- `steamBridgeInstallPortComplete.test.ts` (steamInstallPortComplete shape): `DELETED_DIRS`, `DELETED_MODULES`, `FORBIDDEN` typed empty (95-13 to 95-15 fill them), `KEPT` (both crate manifests, `session/bridgeShims.ts`, `session/bridgeReplies.ts`), `SELF`, `SCANNED_FILES_FLOOR = 1300` (walk measured 1,343), the empty-walk test that fails the floor, and detector tests that run planted forbidden symbols, deleted-dir and deleted-file imports through `findHits` against planted lists (and a comment-only variant that must not fire).
- `CRATE_FORBIDDEN` over `gamelib-steambridge/src`: `std::process::Command` (plain and braced import), `Command::new(`, `libc::kill`, `PR_SET_PDEATHSIG`, `remove_dir_all`; each fires on a planted case, none fires on the same text in a comment, and a `ProcSpec` through the proc seam is legal. Anti-vacuity: 6 source files floor, and the walk read `lib.rs`, `ops.rs`, `launch_exe.rs`.
- Rescheduled all 29 rows in the four schedule tests, widened `RouterBranch.deletedBy`, and updated the pinned maps and the D30 poll-control comment. Every changed row's comment names "95-04 (D-05)" or "95-04 (D-06)".

## Importer pass (raw, comments intact, beside `findImporters`)

Method: `grep -w` of each export name over non-test `src` and `meta` files, comments included, then each hit read to tell a real call from a comment mention; `findImporters` is exercised by the four schedule tests, which pass.

| Row | File | Non-test importers found | Phase of each importer | Value chosen |
|---|---|---|---|---|
| steaminstallSharedRedist | session/installShims.ts | bridge/sharedRedistInstall.ts | 95.1 (ports and deletes) | 95.1 |
| parseSharedRedistReply | session/installReplies.ts | bridge/sharedRedistInstall.ts | 95.1 | 95.1 (A4 holds: no 96 file imports it) |
| installResultForRefusal | installFlight.ts | gameInstallBridge.ts | 95.2 | 95.2 |
| ensureBuiltInEngineForInstall | gameInstallBridge.ts | gameInstallBridge.ts, router/steamRouter.ts, bridge/bridgeLaunchNotices.ts | 95.2 relocates it; the two others are 96 and keep calling the relocated export | 95.2 (row and ROUTER_BRANCHES) |
| steamsvcSessionAcquire | session/steamsvcShims.ts | session/sessionShim.ts (acquireAuthenticated) | 95.2 | 95.2 |
| acquireAuthenticated | session/sessionShim.ts | gameInstallBridge.ts (production); services/types.ts and testUtils/testSteamUser.ts are type or test support | 95.2 | 95.2 |
| steamlibBridgeInstalled | mirror/libraryShims.ts | bridgeInstallState.ts, called only by gameInstallBridge.ts | 95.2 | 95.2 |
| steaminstallReadAcfInstalledDepots | session/installShims.ts | verifyBridge.ts | 95.3 | 95.3 |
| steaminstallDownloadDepots | session/installShims.ts | updateBridge.ts | 95.3 | 95.3 |
| steaminstallVerify | session/installShims.ts | verifyBridge.ts | 95.3 | 95.3 |
| steaminstallEstimateUpdate | session/installShims.ts | updateBridge.ts | 95.3 | 95.3 |
| steaminstallBridgeUpdateContext | session/installShims.ts | updateBridge.ts, verifyBridge.ts | 95.3 | 95.3 |
| parseAcfInstalledDepotsReply | session/installReplies.ts | verifyBridge.ts | 95.3 | 95.3 |
| parseDepotOutcome | session/installReplies.ts | updateBridge.ts, verifyBridge.ts | 95.3 | 95.3 |
| parseEstimateReply | session/installReplies.ts | updateBridge.ts | 95.3 | 95.3 |
| parseBridgeUpdateContext | session/installReplies.ts | updateBridge.ts, verifyBridge.ts | 95.3 | 95.3 |
| uninstallBridgeGame | uninstallBridge.ts | router/steamRouter.ts (the call); bridgeInstallState.ts, library/installRoot.ts, uninstallBottle.ts are comments | 95.3 deletes the file; the router call is re-pointed | 95.3 (row and ROUTER_BRANCHES) |
| updateBridgeAnswer | bridge/bridgeUpdateRoute.ts | router/steamRouter.ts | 95.3 re-points the router call to Rust's answer | 95.3 (both rows and ROUTER_BRANCHES) |
| gatherRemovalFacts | router/uninstallFacts.ts | router/steamRouter.ts (call), session/launchShims.ts (type import only) | 95.3 must move the facts into Rust and re-point the router call | 95.3 (caveat below) |
| steamlibBridgeUninstalled | mirror/libraryShims.ts | bridgeInstallState.ts, called only by uninstallBridge.ts | 95.3 | 95.3 |
| steamlibUpdateInvalidate | mirror/updateShims.ts | updateBridge.ts | 95.3 | 95.3 |
| steaminstallInstall | session/installShims.ts | installFlight.ts | 96 (row installDepotDownload, bottleInstallRoute.ts) | 96 (D-06) |
| parseInstallReply | session/installReplies.ts | installFlight.ts | 96 | 96 (D-06) |
| parseBooleanReply | session/installReplies.ts | downloadmanager/downloadqueue.ts (the real call at line 140) | 93; no 95-family file calls it | 93 (D-06) |
| nativeInstallsInFlight | gameSessionState.ts (member) | installFlight.ts (96), bridge/bridgeLaunchUpdateGate.ts (96), session/refreshShim.ts (98), mirror/libraryShims.ts reconcile helper (101), updateBridge.ts and verifyBridge.ts (95.3); downloadmanager/utils.ts is a comment | latest live caller 101 | 101 (D-06, differs from the table's 98) |
| steamlibSessionNative | mirror/sessionShims.ts | gameSessionState.ts (TokenedInFlightMap set and delete, the member's own class) | follows the member, 101 | 101 (D-06, differs from the table's 98) |
| invokeSteamPoll | pollRust/rustSteamPoll.ts | library/runningPoll.ts (101), installReconcile.ts (101), installPolling.ts (98), macArch.ts (96), gameInstallBridge.ts (95.2), and acfState.ts, acfUpdateState.ts, installStop.ts (no schedule row) | latest scheduled caller 101 | 101 (D-06) |

Counts: 29 distinct rows (services 19 occurrences, lib 6, launch 5 with `updateBridgeAnswer` twice and `ensureBuiltInEngineForInstall` and `uninstallBridgeGame` repeated from services, plus the pinned-map entries; 46 raw occurrences at HEAD, 0 now).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] nativeInstallsInFlight and steamlibSessionNative table value (98) contradicts the importer pass**
- **Found during:** Task 2 importer pass
- **Issue:** The plan's table named `session/refreshShim.ts` (98) as the last caller. `mirror/libraryShims.ts`'s `reconcileCalls` also reads `nativeInstallsInFlight.keys()` and belongs to the `steamlibReconcile` row (101). Retiring at 98 would delete the member under a live reader; `steamlibSessionNative`'s one caller is the member's own class.
- **Fix:** Both rows, and the pinned maps, say 101, with the reason in the row comment (the plan says a pass result that disagrees with the table wins).
- **Files modified:** steamLibShimSchedule.test.ts
- **Commit:** ce1f04965

**2. [Rule 3 - Blocking] No GOLDEN constant in the gate**
- **Issue:** The plan lists `GOLDEN` among the constants, but the crate has no `tests/fixtures/golden` yet and an unused constant fails type-check strictness; a KEPT manifest row would fail.
- **Fix:** Left out, with a comment saying the recording plan adds its `MANIFEST.json` to KEPT.
- **Files modified:** steamBridgeInstallPortComplete.test.ts
- **Commit:** 54acf178f

## Flagged for later plans

- `gatherRemovalFacts` is 95.3 because `uninstallFacts.ts`'s own header says its last input (`isBridgeAuthoritativeForInstallState`) is 95's, but `router/steamRouter.ts`'s `uninstall` member still calls it for the native route too. If 95.3 cannot move the poll roots, known installs and protected roots into Rust, this row must move again; it must not be deleted under the router.
- `acfState.ts`, `acfUpdateState.ts` and `installStop.ts` call `invokeSteamPoll` but have no schedule row (ADJACENT or phase90-helper); they do not change the 101 value, but 101's deletion must reach them.
- Flagged assumption (spec-less edge probe): the STM-03 edge-coverage row stays unclassified and unresolved; this plan changes gates only and claims no edge.

## Verification

- `steamBridgeInstallPortComplete.test.ts`: 11 tests pass. The four schedule tests: 173 pass. All `PortComplete|ShimSchedule` suites: 25 suites, 2,050 tests pass.
- Summed `^\s+[A-Za-z]+: 95,?\s*$` over the four files: 0 (HEAD was 46). `grep -c "95-04 (D-06)"` in the services schedule: 4 (the plan wanted at least 3).
- `pnpm codecheck` clean; `npx prettier --check` clean over the five files.

## Known Stubs

None. The empty `DELETED_MODULES`, `DELETED_DIRS` and `FORBIDDEN` are the plan's scaffold, filled by 95-13 to 95-15.

## Threat Flags

None. The file adds test code only.

## Self-Check: PASSED

- FOUND: src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
- FOUND commit 54acf178f and ce1f04965 (both ancestors of HEAD)
