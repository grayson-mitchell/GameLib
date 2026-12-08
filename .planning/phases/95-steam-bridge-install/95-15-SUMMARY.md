---
phase: 95-steam-bridge-install
plan: 15
subsystem: steam-bridge
tags: [import-parse, interface-versions, managed-imports, oracle-retirement, deletion-gate, sc4, rust]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-05 the coverage golden family; 95-13 and 95-14 the gate scaffold, its lists and the shrunk survivors; the gamelib-scan reader vectors and readers test
provides:
  - importParse.ts, interfaceVersions.ts and managedImports.ts deleted with interfaceVersions.test.ts, managedImports.test.ts and fixtures/objdumpImports.ts (ROADMAP 95 SC4)
  - the coverage and scan-readers oracle runners retired; their goldens and reader vectors stay committed and replay in Rust
  - steamBridgeInstallPortComplete.test.ts holds the complete Phase 95 DELETED, DELETED_ORACLE_RUNNERS, FORBIDDEN and KEPT lists
  - the phase's full suite is green
affects: [95.1, 95.2, 95.3, 96, 97, 101]

actuals:
  tokens: 40000
  tasks: 2
  commits: 2
plan_head_before: 232a264c162df1c3865cf031b92e879f5e8e7041
plan_head_after: 7dd966accabee18fd2d19a3d2eedaad814d60163

tech-stack:
  added: []
  patterns:
    - "A fixture-tree test that used a deleted TS reader to check its builder pins the bytes the builder writes instead (MZ header, NUL-terminated #Strings entries); the reader's own behaviour is the Rust readers test"

key-files:
  created: []
  modified:
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
    - src/backend/__tests__/diPhaseGates.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/importScan.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/fixtures/managedPe.ts
    - src/backend/testUtils/steamBridgeOracle/__tests__/treeSpec.test.ts
    - .planning/phases/95-steam-bridge-install/deferred-items.md
  deleted:
    - src/backend/storeManagers/steam/bridge/importParse.ts
    - src/backend/storeManagers/steam/bridge/interfaceVersions.ts
    - src/backend/storeManagers/steam/bridge/managedImports.ts
    - src/backend/storeManagers/steam/bridge/__tests__/interfaceVersions.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/managedImports.test.ts
    - src/backend/storeManagers/steam/bridge/__tests__/fixtures/objdumpImports.ts
    - src/backend/__tests__/oracle/steamBridgeCoverage.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgeScanReaders.oracle.test.ts

key-decisions:
  - "The two oracle runners are deleted whole (as the plan says), not narrowed through retiredCases: their last TS (BARE_ACCESSOR_FAMILY and the interface-version cases) went with interfaceVersions.ts, so no case is left to run. The 25-case coverage floor and the reader vectors stay committed and replay in Rust (golden_coverage compared 25, floor 25; the readers test replays managed and interface-version vectors)"
  - "bufferReader was removed from fixtures/managedPe.ts: its only caller was the deleted managedImports reader, and it would have been a new knip finding"
  - "The runtimeLoadedSteamApiMarker FORBIDDEN entry exempts meta/bridgeCensus.ts, which defines its own unrelated local message helper of that name (same device as partitionManagedImports and readVersionsOrEmpty)"

requirements-completed: []
---

# Phase 95 Plan 15: Last three TS bridge modules deleted, runners retired, final lists gated, full suite green

The TS import-table parser, interface-version resolution and managed-assembly reader are gone, and the Phase 95 deletion
gate now holds the complete lists, so every recorded behaviour of these modules is replayed only in Rust.

## Tasks

| Task | Name | Commit |
| ---- | ---- | ------ |
| 1 | Tracer: importer pass, then the three modules, their tests and the two finished runners deleted | a015741e9 |
| 2 | The final Phase 95 lists in the port-complete gate, then the full suite | 7dd966acc |

## Raw importer pass (Task 1)

`grep -rnE "importParse|interfaceVersions|managedImports|objdumpImports" src meta`, comments intact. Importers of the
modules (not the unrelated `interfaceVersions` verdict field):

- own tests: `interfaceVersions.test.ts`, `managedImports.test.ts`: deleted
- the two oracle runners: `steamBridgeCoverage.oracle.test.ts`, `steamBridgeScanReaders.oracle.test.ts`: deleted
- `diPhaseGates.test.ts` line 680 (the owned-list entry for `interfaceVersions.ts`): entry dropped, floor 42 -> 41
- `importScan.test.ts` (imported `importParse` and `objdumpImports` for its parser cases): not in the plan's list, flagged
  by the orchestrator; the parser and DLL-name describes were removed, the rustInvoke wrapper cases kept
- `testUtils/steamBridgeOracle/__tests__/treeSpec.test.ts` (imported `readManagedSteamApiImports`): not in the plan's
  list; the assertion now pins the builder's bytes
- no non-test, non-oracle importer in `src` or `meta` (the `meta/bridgeCensus.ts` hits are comments and the verdict field)

## Full suite (Task 2), summary lines

- `pnpm exec jest src/backend meta`: `Test Suites: 6 skipped, 679 passed, 679 of 685 total`; `Tests: 71 skipped, 16416 passed`
- schedule and port-complete gates (7 suites): `Tests: 321 passed, 321 total`
- `cargo test -p gamelib-scan -p gamelib-steaminstall -p gamelib-steamlaunch -p gamelib-steamsvc -p gamelib-steambridge -p gamelib-steambridge-cli`: every `test result` line `ok`, none failed (`golden coverage: compared 25 floor 25`; readers: 4 passed)
- `pnpm codecheck`: clean (both tsc projects)
- `pnpm planning-gates`: `12/12 planning gates passed`
- `pnpm smoke:sidecar`: `PASS: built, started, wrote __GAMELIB_SIDECAR_READY__ ... exited 0 on stdin EOF`
- `npx prettier --check` over every touched source file: clean

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Two importers outside the plan's file list**
- **Found during:** Task 1, importer pass
- **Issue:** `importScan.test.ts` and `treeSpec.test.ts` imported the deleted modules; the plan's stop rule treats an unexpected importer as a missed survivor. Both are tests of the deleted code's behaviour, not production callers, and the orchestrator named `importScan.test.ts` in advance.
- **Fix:** removed the parser cases (Rust owns the import-table read) and rewrote the one reader-based assertion to pin the tree builder's bytes. No shim or schedule row needed.
- **Files modified:** `importScan.test.ts`, `treeSpec.test.ts`, `fixtures/managedPe.ts` (dead `bufferReader` removed)
- **Commit:** a015741e9

**2. [Rule 3 - Blocking] FORBIDDEN needed an exemption for `meta/bridgeCensus.ts`**
- `runtimeLoadedSteamApiMarker` is also a local helper there; the entry carries `except: ['meta/bridgeCensus.ts']`.
- **Commit:** 7dd966acc

## Deferred Issues

`pnpm find-deadcode` reports seven `types` findings not in `meta/knip-baseline.txt` (`ManagedScanAnswer`,
`SteambridgeCliContract`, `WalkedImporterPe`, `WalkedRuntimeDll`, `PeDelayImportScanResult`, `AnonymousClientSlice`,
`ManagedPeSpec`). They are identical at the 95-14 head (checked in a throwaway worktree, since removed), so they predate
this plan; logged in `deferred-items.md`. This plan removed the one finding it was handed (`importParse.ts`
`runtimeLoadedSteamApiMarker`).

## Flagged assumption (spec-less edge probe)

The STM-03 edge-coverage row stays unclassified and unresolved at the end of Phase 95, carried to 95.3's live gate and
not claimed verified here. `.planning/REQUIREMENTS.md` does not exist in this worktree, so STM-03 was not marked.

## Known Stubs

None.

## Threat Flags

None. T-95-41 (a deleted module with a live importer) was mitigated by the raw importer pass plus codecheck and the
port-complete gate; T-95-42 (recorded behaviour after runner deletion) by keeping the goldens and reader vectors,
naming them in KEPT, and replaying them in Rust with the floors unchanged.

## Self-Check: PASSED
