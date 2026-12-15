---
phase: 95-steam-bridge-install
plan: 14
subsystem: steam-bridge
tags: [shim-coverage, walk, originals, import-scan, generator, deletion-gate, rust, sc4, g7]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-05 the walk, originals and coverage goldens; 95-07 the Rust shim tables and coverage evaluation; 95-12 the census over the Rust CLIs; 95-13 the placement deletion and the port-complete gate lists
provides:
  - bridgeScan.ts holds only isContainedWithin, findRuntimeLoadedSteamApiDlls, findUnrealLayout and resolveWalkRoot
  - shimOriginals.ts holds only the two filename constants, isGameLibShimBytes, probeOriginalBackup and the SteamExeDrmSignal type
  - importScan.ts holds only scanSteamApiImports
  - ten survivor rows with exact usedBy and the last caller's deletedBy
  - shimCoverage.ts, shimExports.generated.ts, shimCoverage.test.ts and shimTablesRustParity.test.ts deleted; resolveBridgeRoute and BridgeRouteInput gone from bridgeRoute.ts (NOTICE_REASONS kept)
  - meta/gen_vtables.ts emits shim_tables.rs only; the CR-02 family pin reads coverage.rs and shim_tables.rs as text
  - the port-complete gate lists this plan's deletions and forbids 15 removed names
affects: [95-15, 95.3, 96, 97, 101]

actuals:
  tokens: 93000
  tasks: 3
  commits: 3
plan_head_before: de6ef1e8e7a7d3eeae3041a9759570d343270e4d
plan_head_after: 8bf821252c6cb835f4946da494b21d0eed5e86a2

tech-stack:
  added: []
  patterns:
    - "An oracle runner whose TS partly goes keeps the cases for the kept exports in compare mode and passes the deleted ones to `retiredCases`; the manifest sees the union (`[...CASES ids, ...retired].sort()`), so the committed count and floor do not move"
    - "A pin that compared two TS tables reads the Rust source text instead (a const's literal between `pub const NAME:` and the closing `];`), with a negative control for each direction"

key-files:
  created: []
  modified:
    - src/backend/storeManagers/steam/bridge/bridgeScan.ts
    - src/backend/storeManagers/steam/bridge/shimOriginals.ts
    - src/backend/storeManagers/steam/bridge/importScan.ts
    - src/backend/storeManagers/steam/bridge/bridgeRoute.ts
    - src/backend/storeManagers/steam/bridge/bridgeVerdict.ts
    - src/backend/storeManagers/steam/stores.ts
    - src/backend/storeManagers/steam/bridge/__tests__/bridgeScan.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/importScan.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/bridgeRoute.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/bridgeUpdateFollowUps.test.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
    - src/backend/__tests__/diPhaseGates.test.ts
    - src/backend/__tests__/oracle/steamBridgeWalk.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgeOriginals.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgeCoverage.oracle.test.ts
    - meta/gen_vtables.ts
    - meta/__tests__/gen_vtables.test.ts
    - meta/steamLineCeiling.cjs
    - src-tauri/crates/gamelib-steambridge/src/shim_tables.rs
  deleted:
    - src/backend/storeManagers/steam/bridge/shimCoverage.ts
    - src/backend/storeManagers/steam/bridge/shimExports.generated.ts
    - src/backend/storeManagers/steam/bridge/__tests__/shimCoverage.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/shimTablesRustParity.test.ts

key-decisions:
  - "BridgeScanDeps shrank to `{ isShimBytes }` and is no longer exported: the importer-PE walk was its only reader of `scanImports` and `warn`, and every remaining caller passes only `isShimBytes`"
  - "ORIGINAL_BACKUP_SUFFIX stays in shimOriginals.ts as a private const: probeOriginalBackup is its only reader, and meta/bridgeCensus.ts keeps its own copy"
  - "The walk, originals and coverage oracles keep the TS run of the cases for the surviving exports (22 walk, 6 originals, 7 coverage) and retire 14, 30 and 18 cases; every golden stays committed and counted, so no MANIFEST or floor changed and compare mode stayed green"
  - "The port-complete gate's `Forbidden` gained an optional `except` file list, used for `partitionManagedImports` and `readVersionsOrEmpty` only: meta/bridgeCensus.ts names its own CLI-backed dependency and helper by those words, and they are not the deleted TS"

requirements-completed: []

duration: 100 min
completed: 2026-12-08
---

# Phase 95 Plan 14: Shim coverage tables and shared bridge files Summary

**Three shared bridge files shrank to what 96, 97 and 101 import, the TS shim coverage tables are gone so the Rust ones are the only source, and the generator writes Rust only.**

## Importer pass (raw, comments intact, beside `findImporters`)

Method: `grep -w` of each export name over non-test `src` and `meta` files, comments included, then each hit read to tell a real call from a comment or a same-named local. The schedule test's `findImporters` word check then confirmed each row's `usedBy` exactly. The pass matched the plan's expectation for every file.

| Export | File | Non-test importers found | Verdict |
|---|---|---|---|
| isContainedWithin | bridgeScan.ts | moveNative.ts, drm/stageDrmBottle.ts, drm/drmRestore.ts, originalRestore.ts, shimOriginals.ts; bridgeConfig.ts defines its own local function of the name | kept, deletedBy 101 (moveNative.ts is the last caller) |
| findRuntimeLoadedSteamApiDlls | bridgeScan.ts | directLaunchBridge.ts, drm/drmRestore.ts, drm/stageDrmTypes.ts, originalRestore.ts | kept, deletedBy 97 |
| findUnrealLayout | bridgeScan.ts | directLaunchBridge.ts, drm/drmRestore.ts, drm/drmScanExe.ts, drm/stageDrmTypes.ts | kept, deletedBy 97 |
| resolveWalkRoot | bridgeScan.ts | directLaunchBridge.ts, drm/drmRestore.ts | kept, deletedBy 97 |
| BridgeImportScan, findSteamApiImporterPes, readFileEffectiveArch, ManagedScanResult, servedFamiliesFor, partitionManagedImports, scanManagedSteamApi | bridgeScan.ts | none (meta/bridgeCensus.ts names `partitionManagedImports` and `scanManagedSteamApi` as its own CLI-backed dependency and in a comment) | deleted |
| BRIDGE_SHIM_FILENAME, BRIDGE_SHIM64_FILENAME | shimOriginals.ts | bridge/bridgeUpdateFollowUps.ts; testUtils/steamBridgeOracle/fixtureTrees.ts | kept, deletedBy 95.3 |
| isGameLibShimBytes | shimOriginals.ts | directLaunchBridge.ts, drm/drmRestore.ts, originalRestore.ts; meta/bridgeCensus.ts keeps a local copy | kept, deletedBy 97 |
| probeOriginalBackup | shimOriginals.ts | drm/drmRestore.ts, originalRestore.ts | kept, deletedBy 97 |
| SteamExeDrmSignal (type) | shimOriginals.ts | bridge/shimDrmWrapper.ts | kept (type, no row) |
| PlaceShimResult, PlaceShimResultBase, OriginalFingerprints, ORIGINAL_BACKUP_SUFFIX, collectOriginalFingerprints, backupFingerprintChanged, backupOriginalBeforeOverwrite, isByteIdentical, readVersionsOrEmpty, restoreOriginalIfBackedUp | shimOriginals.ts | comments, and meta/bridgeCensus.ts's own copies; bridgeUpdateFollowUps.test.ts used backupOriginalBeforeOverwrite | deleted |
| scanSteamApiImports | importScan.ts | directLaunchBridge.ts | kept, deletedBy 97 |
| parseSteamApiImports | importScan.ts | importScan.test.ts only | deleted |

After the pass no source in the three files imports `importParse`, `interfaceVersions`, `managedImports` or `shimCoverage` (summed count 0, was 5).

## Performance

- **Duration:** about 100 min
- **Tasks:** 3 of 3 (Task 1 is the tracer; its verify ran end to end and passed, so the work expanded)
- **Files modified:** 24 (508 insertions, 8,104 deletions)

## Accomplishments

- bridgeScan.ts 546 -> 209 lines, shimOriginals.ts 371 -> 77, importScan.ts 92 -> 77.
- Ten survivor rows in `steamServicesShimSchedule.test.ts`, each with `why`, an exact `usedBy` and the last caller's phase.
- 62 oracle cases retired (14 walk, 30 originals, 18 coverage) with their goldens still committed and counted; the cases for the kept exports still run in compare mode.
- The generator no longer writes `shimExports.generated.ts`; `shim_tables.rs` is the one generated table, held equal to the generator's output by the existing drift test.
- The CR-02 family pin now reads `BARE_ACCESSOR_FAMILY` from `coverage.rs` and the served rows of each arch from `shim_tables.rs`, with an anti-vacuity check and a negative control for each direction.
- The full `pnpm exec jest src/backend meta` run: 683 suites passed, 6 skipped; 16,490 tests passed.

## Task Commits

1. **Task 1: tracer, shrink the three files, row the survivors** - `c05ed5620`
2. **Task 2: retire the TS coverage tables, generator emits Rust only** - `fdd7a1ce7`
3. **Task 3: the port-complete gate records the deletions** - `8bf821252`

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] shimCoverage.test.ts deleted in Task 1, not Task 2**
- **Found during:** Task 1 codecheck
- **Issue:** the test imported `parseSteamApiImports`, which Task 1 deletes, so `pnpm codecheck` (in Task 1's verify) failed.
- **Fix:** `git rm` of the file in the Task 1 commit; Task 2 deletes the rest of the coverage files.
- **Commit:** c05ed5620

**2. [Rule 3 - Blocking] bridgeUpdateFollowUps.test.ts re-pointed (not in the plan's file list)**
- **Found during:** Task 1 codecheck
- **Issue:** its placement fake ran the real `backupOriginalBeforeOverwrite`, deleted here.
- **Fix:** the fake copies a non-shim target to `.gamelib-orig` inline (the rule the Rust placement owns and the originals golden pins), then writes the shim. All four of its tests pass unchanged.
- **Commit:** c05ed5620

**3. [Rule 3 - Blocking] shim_tables.rs regenerated**
- **Found during:** Task 2
- **Issue:** the generated file's header named the deleted parity test and `shimCoverage.ts`; its committed-equals-generated test would fail once the generator header changed.
- **Fix:** header text updated in the generator and `pnpm gen-vtables` rerun; the diff is the header only (2 insertions, 3 deletions).
- **Commit:** fdd7a1ce7

**4. [Rule 1 - Bug] diPhaseGates OWNED_66_3 count 14 -> 13**
- **Found during:** Task 2 verify
- **Issue:** removing `shimCoverage.ts` from the list left the `toHaveLength(14)` assertion false.
- **Fix:** count and its history comment updated.
- **Commit:** fdd7a1ce7

**5. [Rule 3 - Blocking] Survivor `usedBy` includes name-only matches**
- **Issue:** the schedule's word check names `bridgeConfig.ts` (a local `isContainedWithin`), `meta/bridgeCensus.ts` (a local `isGameLibShimBytes`) and `testUtils/steamBridgeOracle/fixtureTrees.ts` (a real import of the two filename constants).
- **Fix:** listed in `usedBy` with the reason in `why`. The fixture file's import is real: 95.3 must re-point it when it deletes the two constants.
- **Commit:** c05ed5620

**6. [Rule 3 - Blocking] `except` list on the port-complete gate's Forbidden type**
- **Issue:** `meta/bridgeCensus.ts` names its CLI-backed `partitionManagedImports` dependency and `readVersionsOrEmpty` helper; the gate's word match convicted them.
- **Fix:** an optional per-name `except` file list, used for those two names only, with a planted guard proving the exemption holds for the named file and no other.
- **Commit:** 8bf821252

## Issues Encountered

- `pnpm find-deadcode` reports one new finding from this plan: `importParse.ts`'s `runtimeLoadedSteamApiMarker` has no importer now. `importParse.ts` is 95-15's to delete, so it was left. Seven other knip findings (`meta/gamelibSteambridgeCli.ts` types, `scanTypes.ts` `PeDelayImportScanResult`, `anonPics.ts` `AnonymousClientSlice`, `treeSpec.ts` `ManagedPeSpec`) name files this plan did not touch.

## Notes for 95-15 and later

- `importScan.test.ts` still imports `importParse` for its parser cases (`parseSteamApiImportTable`, `parseImportedDllNames`), and `fixtures/objdumpImports.ts` feeds them; 95-15 deletes both with `importParse.ts`. `interfaceVersions.ts` is still imported by `interfaceVersions.test.ts` and the scan-readers, verdict and coverage oracles (the coverage oracle's 7 surviving cases); 95-15 retires those when it deletes the module.
- The `placeShimForGame:` warning text the walk and originals goldens pin was emitted only by the deleted functions, so neither file carries it now. The port-complete gate's `(?!:)` lookahead on `placeShimForGame` stays harmless; the goldens are replayed by the Rust walk and originals tests.
- `router/steamRouter.ts`'s `uninstall` still calls `uninstallBridgeGame` and `gatherRemovalFacts`. Neither is in this plan's scope; both are 95.3's (the 95-04 table) and were left alone.
- `meta/bridgeCensus.ts` keeps local copies of `isGameLibShimBytes` and `ORIGINAL_BACKUP_SUFFIX` by design (the census runs outside the app).

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path or trust-boundary file access: this plan only deletes TS and moves a table's single source to Rust.

## Self-Check: PASSED
