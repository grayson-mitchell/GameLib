---
phase: 99-sidecar-deletion
plan: 10
subsystem: testing
tags: [jest, ipc-contract, test-relocation, knip]

requires:
  - phase: 99-sidecar-deletion (plan 05)
    provides: relocated `censusFloor`, `indexed` and `stripSourceComments` helpers
provides:
  - IPC contract tests (channel ownership, allow-list, schemas, per-domain declarations) in the Meta project
  - tests of `src/common` and `src/frontend` code beside that code
  - `meta/testUtils/{ipcDomainParse,ipcSchemaFixtures,gameInfoFixtures}.ts`
affects: [99-12, 99-13, 99-15]

actuals:
  tokens: 13126
  tasks: 3
  commits: 5
plan_head_before: 7b98621a5da79b455a74fbf4636e3cd35a1114aa
plan_head_after: 80d94b27c9d46969317ecd861191c66bd970d937

tech-stack:
  added: []
  patterns:
    - "A file under meta/ imports src/ by relative path, never by the `common/` alias (knip reads the alias as an unlisted package)"

key-files:
  created:
    - meta/testUtils/ipcDomainParse.ts
    - meta/testUtils/ipcSchemaFixtures.ts
    - meta/testUtils/gameInfoFixtures.ts
  modified:
    - src/backend/testUtils/ipcDomainParse.ts
    - meta/gameInfoNarrowingBaseline.json
    - src/frontend/screens/Library/components/FilterChipRow/__tests__/chipLabels.realI18next.test.ts
  moved:
    - "src/backend/sidecar/__tests__/ipcDomainCensus.test.ts -> meta/__tests__/ipcDomainCensus.test.ts"
    - "src/backend/sidecar/__tests__/nativeChannelOwnership.test.ts -> meta/__tests__/nativeChannelOwnership.test.ts"
    - "src/backend/sidecar/__tests__/rendererAllowList.test.ts -> meta/__tests__/rendererAllowList.test.ts"
    - "src/backend/sidecar/__tests__/gameDetailsImportGate.test.ts -> meta/__tests__/gameDetailsImportGate.test.ts"
    - "src/backend/sidecar/__tests__/installFlows.test.ts -> meta/__tests__/installFlows.test.ts"
    - "src/backend/sidecar/__tests__/gamelibNamespaceLoad.test.ts -> meta/__tests__/gamelibNamespaceLoad.test.ts"
    - "src/backend/sidecar/__tests__/ipcSchemas/appShell.test.ts -> meta/__tests__/ipcSchemas/appShell.test.ts"
    - "src/backend/sidecar/__tests__/ipcSchemas/gameInfoParity.test.ts -> meta/__tests__/ipcSchemas/gameInfoParity.test.ts"
    - "src/backend/sidecar/__tests__/ipcSchemas/humble.test.ts -> meta/__tests__/ipcSchemas/humble.test.ts"
    - "src/backend/sidecar/__tests__/ipcSchemas/logger.test.ts -> meta/__tests__/ipcSchemas/logger.test.ts"
    - "src/backend/sidecar/__tests__/ipcSchemas/mainWindowTestStubs.test.ts -> meta/__tests__/ipcSchemas/mainWindowTestStubs.test.ts"
    - "src/backend/sidecar/__tests__/ipcSchemas/queueStorePush.test.ts -> meta/__tests__/ipcSchemas/queueStorePush.test.ts"
    - "src/backend/sidecar/__tests__/ipcSchemas/runnerMiscEngine.test.ts -> meta/__tests__/ipcSchemas/runnerMiscEngine.test.ts"
    - "src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts -> meta/__tests__/ipcSchemas/sidecarInternal.test.ts"
    - "src/backend/sidecar/__tests__/ipcSchemas/wineTools.test.ts -> meta/__tests__/ipcSchemas/wineTools.test.ts"
    - "src/backend/testUtils/ipcSchemaFixtures.ts -> meta/testUtils/ipcSchemaFixtures.ts"
    - "src/backend/testUtils/gameInfoFixtures.ts -> meta/testUtils/gameInfoFixtures.ts"
    - "src/backend/testUtils/ipcDomainParse.ts -> meta/testUtils/ipcDomainParse.ts (one-line re-export left at the old path)"
    - "src/backend/__tests__/storeMapping.test.ts -> src/common/discounts/__tests__/storeMapping.test.ts"
    - "src/backend/discounts/__tests__/badges.test.ts -> src/common/discounts/__tests__/badges.test.ts"
    - "src/backend/discounts/__tests__/storeSearchBadges.test.ts -> src/common/discounts/__tests__/storeSearchBadges.test.ts"
    - "src/backend/__tests__/titleMatch.test.ts -> src/common/matching/__tests__/titleMatch.test.ts"
    - "src/backend/launchrust/__tests__/knownFixes.shims.test.ts -> src/common/__tests__/overlayBaseEnv.test.ts"
    - "src/backend/storeManagers/steam/__tests__/steamInstallFormContracts.test.ts -> src/common/types/__tests__/steamInstallFormContracts.test.ts"
    - "src/backend/__tests__/storeKinds.test.ts -> src/frontend/helpers/__tests__/storeKinds.test.ts"
  deleted: []

key-decisions:
  - "Census case (a) and its near-miss are deleted for the D-06 ledger: they guarded channel registrations in a sidecar that cannot come back; `nodeRetired` (99-15) owns that rule"
  - "`sharedConstants` and `TRANSPORT` are dropped from the parser: case (a) was their last caller"
  - "`infoPortComplete.test.ts` is left alone because 99-12 deletes it in the same wave"

requirements-completed: [RET-03]

coverage:
  - id: D1
    description: "IPC channel census, ownership, allow-list and schema tests run in the Meta project against the same contract files"
    requirement: "RET-03"
    verification:
      - kind: unit
        ref: "pnpm exec jest --selectProjects Meta"
        status: pass
    human_judgment: false
  - id: D2
    description: "Tests of shared and renderer code run in the Common and Frontend projects"
    requirement: "RET-03"
    verification:
      - kind: unit
        ref: "pnpm exec jest --selectProjects Common Frontend"
        status: pass
    human_judgment: false

duration: 66min
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 10: IPC contract and shared-code test relocation Summary

**22 test suites and 3 helpers left `src/backend`: 15 IPC contract suites now run in Meta, 6 in Common and 1 in Frontend, with equal case counts apart from the two census cases about sidecar registrations.**

## Performance

- **Duration:** about 66 min
- **Started:** 2026-12-23T08:57:42Z
- **Completed:** 2026-12-23T10:03:41Z
- **Tasks:** 3
- **Files changed:** 28

## Task Commits

1. **Task 1 (tracer): census, ownership, allow-list and parser** - `cbc0961fba`
2. **Task 2: schema tests, three sidecar tests, two fixture helpers** - `e119d992b1`
3. **Task 3: shared and renderer tests** - `47ccabee67`
4. **Stale comment pointer** - `d33cbcc776`
5. **Dead-code ratchet fix** - `80d94b27c9`

## Case counts against the baseline

479 before, 477 after, over the 22 moved suites. One file differs: `ipcDomainCensus` 14 -> 12 (case (a) "every registered channel is declared in its paired domain file" and its near-miss). The other 21 are equal. `DECLARATIONS_FLOOR` (284), the declaration total (290) and the owner-less count (56) are unchanged.

## Verification

| Check | Result |
| --- | --- |
| jest Meta (full) | 110 suites passed, 2 skipped; 3212 tests passed, 28 skipped |
| jest Common + Frontend | 462 suites, 8172 tests passed (run after task 3; the later edit is one comment, its file re-run 8/8) |
| jest Backend | 97 of 98 suites; 4269 passed, 2 failed, 1 skipped (see below) |
| `pnpm codecheck` | exit 0 |
| `pnpm lint` | production and tests ceilings PASS |
| `pnpm find-deadcode` | PASS, 299 baselined findings |
| gameinfo-narrowing and jest.mock ratchets | PASS |
| prettier `--check` over changed `.ts`/`.json` | clean |

Planting one channel name in `appShell.ts` turned the census red (cases (c) and (d)); the file was then restored.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The move broke `pnpm find-deadcode`**
- **Found during:** close-out checks
- **Issue:** 16 new knip findings. Under `meta/`, knip does not apply the `src` tsconfig paths, so `common/...` imports read as an unlisted package and two schema exports read as unused. `sharedConstants` had no caller left.
- **Fix:** relative imports in the moved meta files (the existing `meta/` convention); `sharedConstants` and `TRANSPORT` removed. The plan asked for `TRANSPORT` to be re-rooted; it is gone instead.
- **Committed in:** `80d94b27c9`

**2. [Rule 1 - Bug] Comment pointing at the old namespace test path**
- **Fix:** repointed in `chipLabels.realI18next.test.ts`
- **Committed in:** `d33cbcc776`

**Total deviations:** 2 auto-fixed.

`gamelibNamespaceLoad` also lost its `jest.unmock('i18next')`: the manual mock it defeated belongs to the Backend project only.

## Issues Encountered

- **Backend is red on this branch until 99-12 lands.** `src/backend/__tests__/infoPortComplete.test.ts` lists the old paths of `badges.test.ts` and `storeSearchBadges.test.ts` under `kept`. 99-12 deletes that file. If 99-12 does not merge, repoint the two paths.
- `.husky/post-checkout` runs `pnpm i` and the helper download on any `git checkout`, including a single-file restore.

## Next Phase Readiness

- 99-13 deletes the re-export at `src/backend/testUtils/ipcDomainParse.ts`; `nativeSeamPortComplete.test.ts` (99-12) is its only importer.
- Other plans that move tests into `meta/` need relative `src/` imports, or `find-deadcode` fails.

## Self-Check: PASSED

All 28 changed files exist and all five commits are ancestors of HEAD.
