---
phase: 99-sidecar-deletion
plan: 07
subsystem: testing
tags: [jest, meta, rust, include-str, sidecar-deletion, knip]

requires:
  - phase: 99-sidecar-deletion
    provides: 99-05 helper paths (src/common/testUtils, meta/testUtils); 99-12 removal of the port gates; 99-TEST-BASELINE.md case counts
provides:
  - the bridge allowlist at src-tauri/crates/gamelib-steamlaunch/data/, read by steamlaunch, steamsvc and the bridge census
  - redist fixtures at src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/
  - meta/scanTypes.ts, meta/steamFilesTypes.ts, meta/fixtures/registeredStores.json, meta/testUtils/storeSchemaVersions.ts
  - nine contract tests in meta/__tests__/
  - no production TypeScript or Rust file reads or imports anything inside src/backend
affects: [99-13]

tech-stack:
  added: []
  patterns: []

key-files:
  created:
    - src-tauri/crates/gamelib-steamlaunch/data/bridge-allowlist.json
    - meta/__tests__/bridgeAllowlist.test.ts
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/route.rs
    - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs
    - src-tauri/crates/gamelib-steaminstall/tests/golden_redist.rs
    - src-tauri/crates/gamelib-steamfiles/tests/fixtures/README.md
    - src-tauri/crates/README.md
    - meta/bridgeCensus.ts
    - meta/gamelibScanCli.ts
    - meta/gamelibSteamfilesCli.ts
    - meta/genStoreTable.ts
    - meta/__tests__/bridgeCensus.test.ts
    - meta/__tests__/isIntelMacRemoved.test.ts
    - meta/knip-baseline.txt
    - src/common/types.ts
    - src/common/types/ipc/settingsSchema.ts
  moved:
    - "src/backend/storeManagers/steam/bridge/bridge-allowlist.json -> src-tauri/crates/gamelib-steamlaunch/data/bridge-allowlist.json"
    - "src/backend/storeManagers/steam/bridge/__tests__/fixtures/sharedRedists/228983-vcredist-2010.vdf -> src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/228983-vcredist-2010.vdf"
    - "src/backend/storeManagers/steam/bridge/__tests__/fixtures/sharedRedists/228986-vcredist-2015.vdf -> src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/228986-vcredist-2015.vdf"
    - "src/backend/storeManagers/steam/bridge/__tests__/fixtures/sharedRedists/228989-vcredist-2022.vdf -> src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/228989-vcredist-2022.vdf"
    - "src/backend/storeManagers/steam/bridge/__tests__/fixtures/sharedRedists/228990-directx-jun2010.vdf -> src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/228990-directx-jun2010.vdf"
    - "src/backend/storeManagers/steam/bridge/__tests__/fixtures/sharedRedists/229004-dotnet-4.5.2.vdf -> src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/229004-dotnet-4.5.2.vdf"
    - "src/backend/storeManagers/steam/bridge/__tests__/fixtures/sharedRedists/229007-dotnet-4.8.vdf -> src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/229007-dotnet-4.8.vdf"
    - "src/backend/storeManagers/steam/bridge/__tests__/fixtures/sharedRedists/229033-physx-9.14.0702.vdf -> src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/229033-physx-9.14.0702.vdf"
    - "src/backend/storeManagers/steam/bridge/__tests__/fixtures/sharedRedists/entries.json -> src-tauri/crates/gamelib-steaminstall/tests/fixtures/shared_redists/entries.json"
    - "src/backend/storeManagers/steam/bridge/__tests__/fixtures/steamworksNetFlatNames.json -> meta/__tests__/fixtures/steamworksNetFlatNames.json"
    - "src/backend/storeManagers/steam/bridge/__tests__/allowlist.test.ts -> meta/__tests__/bridgeAllowlist.test.ts"
    - "src/backend/stores/__tests__/fixtures/registeredStores.json -> meta/fixtures/registeredStores.json"
    - "src/backend/testUtils/storeSchemaVersions.ts -> meta/testUtils/storeSchemaVersions.ts"
    - "src/backend/scanners/scanTypes.ts -> meta/scanTypes.ts"
    - "src/backend/storeManagers/steam/localFiles/steamFilesTypes.ts -> meta/steamFilesTypes.ts"
    - "src/backend/scanners/__tests__/scanChannelParity.test.ts -> meta/__tests__/scanChannelParity.test.ts"
    - "src/backend/stores/__tests__/schemaDescriptor.test.ts -> meta/__tests__/schemaDescriptor.test.ts"
    - "src/backend/stores/__tests__/storePolicyVectors.test.ts -> meta/__tests__/storePolicyVectors.test.ts"
    - "src/backend/stores/__tests__/storeTable.test.ts -> meta/__tests__/storeTable.test.ts"
    - "src/backend/storeManagers/steam/__tests__/metadataCapture.test.ts -> meta/__tests__/metadataCapture.test.ts"
    - "src/backend/storeManagers/steam/__tests__/removeCopies.test.ts -> meta/__tests__/removeCopies.test.ts"
    - "src/backend/storeManagers/steam/__tests__/steamDepotSkipCopyCensus.test.ts -> meta/__tests__/steamDepotSkipCopyCensus.test.ts"
    - "src/backend/storeManagers/steam/localFiles/__tests__/shortcutsFixtures.test.ts -> meta/__tests__/shortcutsFixtures.test.ts"
    - "src/backend/storeManagers/steam/localFiles/__tests__/fixtures/buildShortcutsFixtures.ts -> meta/__tests__/fixtures/buildShortcutsFixtures.ts"
  deleted:
    - src/backend/schemas.ts
    - src/backend/storeManagers/steam/__tests__/fixtures/poolTestWorkerNative.js
    - src/backend/storeManagers/steam/bridge/__tests__/fixtures/importPe.ts
    - src/backend/storeManagers/steam/bridge/__tests__/fixtures/managedPe.ts
    - src/backend/storeManagers/steam/bridge/__tests__/fixtures/steamworksNetContextVersions.json

key-decisions:
  - "isIntelMac gate: the vacuity control looks for the word isMac, because the last isAppleSiliconMac under src/ was a comment in a test this plan moved to meta/"
  - "The logger files and the two orphaned testUtils re-exports stay: 99-13 names them as expected leftovers and deletes them"

requirements-completed: [RET-03]

coverage:
  - id: D1
    description: "Rust and the bridge census read the allowlist and redist fixtures from the crates, as pure renames"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steamlaunch -p gamelib-steamsvc -p gamelib-steaminstall (729 passed, 0 failed)"
        status: pass
      - kind: unit
        ref: "meta/__tests__/bridgeAllowlist.test.ts#the allowlist path inside meta/bridgeCensus.ts exists and yields a non-empty play-verified set (shown red with a wrong path)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Nine contract tests run in the Meta project with their baseline case counts; the allowlist suite gains one"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "pnpm exec jest --selectProjects Meta (4694 passed, 29 skipped, 0 failed)"
        status: pass
    human_judgment: false
  - id: D3
    description: "No production TypeScript imports from src/backend and the IPC wire shape is unchanged"
    requirement: RET-03
    verification:
      - kind: other
        ref: "pnpm codecheck; pnpm check:ipc-contract; git grep for backend imports in src/common, src/frontend, src/preload prints nothing"
        status: pass
    human_judgment: false

duration: 60min
completed: 2026-12-23
status: complete
actuals:
  tokens: 13560
  tasks: 3
  commits: 3
plan_head_before: 0dd92027d3b9e6c3e819a022c3556a0298284889
plan_head_after: f9ce2d58afd7256cc4ff430f18543cc0c5c9f8b9
---

# Phase 99 Plan 07: Data, types and tests out of src/backend Summary

**The bridge allowlist and redist fixtures now live in their crates, nine contract tests and four support files live in `meta/`, and no production TypeScript or Rust file reads anything inside `src/backend`.**

`pnpm find-deadcode` is red after this plan, by design of the plan split (see Issues Encountered). 99-13 clears it.

## Performance

- **Duration:** about 60 min
- **Completed:** 2026-12-23T18:03Z
- **Tasks:** 3
- **Commits:** 3

## Task Commits

1. **Task 1: allowlist and redist fixtures into the crates** - `2606771466` (tracer; verify re-run green before Task 2)
2. **Task 2: store tables, types and contract tests to meta** - `8a7aada355`
3. **Task 3: common types stop importing from the backend** - `f9ce2d58af`

## Case counts of the moved tests

Before is a run at the base commit `0dd92027d3`; it matches the rows of `99-TEST-BASELINE.md`.

| Moved test (now in `meta/__tests__/`) | Before | After |
| --- | --- | --- |
| bridgeAllowlist (was `allowlist`) | 11 | 12 (new: the census allowlist path exists and is non-empty) |
| scanChannelParity | 2 | 2 |
| schemaDescriptor | 5 | 5 |
| storePolicyVectors | 8 | 8 |
| storeTable | 7 | 7 |
| metadataCapture | 5 | 5 |
| removeCopies | 1 | 1 |
| steamDepotSkipCopyCensus | 10 | 10 |
| shortcutsFixtures | 4 | 4 |
| Total | 53 | 54 |

## Verification

| Check | Result |
| --- | --- |
| cargo test, three crates | 729 passed, 0 failed |
| jest Meta (173 suites) | 4694 passed, 29 skipped, 0 failed |
| jest Common, Backend, Frontend, Preload, Relay (run at the Task 3 tree) | 8618 passed, 0 failed (Backend now holds no test) |
| pnpm codecheck, pnpm lint | exit 0, 0 lint errors |
| pnpm check:ipc-contract | up to date |
| gameinfo-narrowing-ceiling, jest-mock-ceiling | PASS (577 files), PASS |
| store table regenerated | `storeTable.json` unchanged |
| prettier --check over the written files | clean (`.planning` is ignored, so no check for this file) |
| pnpm find-deadcode | **FAIL**, 13 findings, see below |

All six jest projects are covered: Backend, Common, Frontend, Preload, Meta, Relay.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] isIntelMac gate lost its vacuity control**
- **Found during:** Task 2
- **Issue:** `meta/__tests__/isIntelMacRemoved.test.ts` greps `src/` for `isAppleSiliconMac` to prove the grep reaches a populated tree. The only remaining match was a comment in `removeCopies.test.ts`, which this plan moved to `meta/`.
- **Fix:** the control now greps for the whole word `isMac`.
- **Committed in:** `8a7aada355`

**2. [Rule 3 - Blocking] Eight vanished knip baseline lines**
- **Found during:** Task 3
- **Issue:** `logger/forwarder.ts` is now an unused file, so its eight baselined unused exports no longer exist as findings.
- **Fix:** removed those eight lines from `meta/knip-baseline.txt`. No line added.
- **Committed in:** `f9ce2d58af`

**3. [Rule 3 - Blocking] Path pointer in `src-tauri/crates/README.md`**
- The scanner-port recipe named the old path of `scanChannelParity.test.ts`; updated (`8a7aada355`).

---

**Total deviations:** 3 auto-fixed (all Rule 3).
**Impact on plan:** none on scope.

## Issues Encountered

- **`pnpm find-deadcode` fails with 13 new findings, all caused by this plan's moves and left for 99-13:**
  - `src/backend/logger/{constants,forwarder,index,stringifyLogValue,targetWriter,types}.ts` (no caller once the `LogWriter` type import went)
  - `src/backend/testUtils/indexed.ts` and `stripSourceComments.ts` (one-line `export *`; their last importers moved)
  - `LOG_FRAME_KIND`, `LogFrame`, `LogFrameBatch`, `LogFrameEntry`, `LogFrameTarget` in `src/common/types/sidecarTransport.ts` (only the logger uses them)

  99-13 lists the logger files and re-exports as what should still be in `src/backend` when it starts, and says to delete whatever loses its last user. The five wire types are not named there; they go with the logger. Until then the knip step in `lint.yml` and `.husky/pre-push` is red.
- The first Meta run had 33 failures: the gate above, and `shimAbiGate`, `wireExtendedCompile` and `msvcCallbackBaseLayout` timing out because a fresh worktree has no `.build-tools/zig` and the download did not finish inside the hook timeout. After copying `.build-tools/` from the main checkout (read only) all three passed, as did the final full Meta run.
- `meta/__tests__/releaseWorkflow.test.ts` and `tauriConf.test.ts` header comments still name the old `allowlist.test.ts` path as the style they were modeled on. Left as history.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

99-13 can delete the tree: nothing in `meta/`, `src/common`, `src/frontend`, `src/preload` or `src-tauri` reads from it. What still names `src/backend` in `meta/` production code is scan configuration (`gameInfoNarrowingCeiling.cjs`, `runnerLiteralSelectors.cjs`), which 99-13 already covers.

## Self-Check: PASSED

The seven key new files exist, the three task commits are ancestors of HEAD and `src/backend/schemas.ts` is gone.
