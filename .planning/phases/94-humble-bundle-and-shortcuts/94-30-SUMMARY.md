---
phase: 94-humble-bundle-and-shortcuts
plan: 30
subsystem: backend
tags: [humble, deletion, delete-gate, d-18, d-23, d-28, sc4, store-mirrors, guards]
status: complete

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: 94-29 every Humble renderer channel is native Rust and the two TS registrations are gone; 94-24 the delete-gate shape and the survivor-row precedent; 94-10 the redaction scan the kept fixtures use
provides:
  - describe('humbleServices') running runSlice(SERVICES) (added red in b2e393585, green in b269e6874)
  - src/backend/humble/ (14 modules and every test, validation.ts included), src/backend/testUtils/humbleOracle/ (with the HAR converter), testHumble.ts, sidecar/humbleSecretStore.ts and meta/backendDiCeilings/humble.json deleted
  - the five common/humble suites in src/common/humble/__tests__/, the literal scan in testUtils/humbleFixtureScan/, the humbleConfigStore mirror in stores/humbleConfigStore.ts (registered until 92)
  - DELETED_IN_PHASE_94 (the ten store_cache/humble_* mirrors), their rows in genStoreTable EXTRA_ROWS
affects: [94-31, 94-32, 92]

requirements-completed: []

actuals:
  # chars/4 over the realized diff (both sides, .planning excluded): about 1.25M chars, deletion dominated; the lines added are about 25k chars (about 6k tokens)
  tokens: 312000
  tasks: 2
  commits: 3

plan_head_before: b7bc3c0099260cc42763e31379f8ba1d9d71ea96
plan_head_after: 567213eb0162fa1e4975d5e3496c34fca9645e37

tech-stack:
  added: []
  patterns:
    - "a floor that follows a deletion moves by exactly the count the plan deleted, with a comment naming the plan and the files"
    - "a deleted store keeps its storeTable row in EXTRA_ROWS and takes a NO_TS_STORE entry in the cache and user-state family suites"

key-files:
  created:
    - src/backend/stores/humbleConfigStore.ts
    - src/common/humble/__tests__/{expirationDisplay,urgencyBadge,keyTypePresentation,viewFilters,loginChromeCss}.test.ts (moved)
    - src/backend/testUtils/humbleFixtureScan/literalScan.ts (moved)
  modified:
    - src/backend/__tests__/humblePortComplete.test.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/sidecar/devSecretVault.ts
    - src/backend/sidecar/isPackagedSidecar.ts
    - src/backend/services/types.ts
    - src/backend/testUtils/testServices.ts
    - src/backend/stores/createStores.ts
    - src/backend/stores/__tests__/fixtures/registeredStores.json
    - src/common/types/humble.ts
    - meta/genStoreTable.ts
    - meta/captureShellScrollback.ts
    - meta/knip-baseline.txt
    - twenty-odd guard suites (listed in the deviations)
  deleted:
    - src/backend/humble (every module and test)
    - src/backend/testUtils/humbleOracle (harImport, harness, wireRecorder and their tests)
    - src/backend/testUtils/testHumble.ts
    - src/backend/sidecar/humbleSecretStore.ts and its suite
    - meta/backendDiCeilings/humble.json

key-decisions:
  - "devSecretVault.ts had no slot left but the two Humble ones, so it keeps only its guardrails (exact-1 env gate, packaged refusal, 0600 file creation, the INSTALLED banner) and returns { path }; the slot read/write/wipe machinery is deleted, Rust's DevVaultHumbleSecretSource owns the same file"
  - "The 'humble-services' boot step keeps its name (bootSourceShape pins it) and now only builds the login-window seam slot"
  - "The 'secret-stores' step keeps its two receipt lines (U-34.5-01 keys off them) and builds nothing"
  - "captureShellScrollback reads the cookie poll cadence from the Rust COOKIE_POLL_INTERVAL in gamelib-humble/src/user/login.rs by source text, the way it already reads LONG_RUNNING_CHANNELS from main.rs"

patterns-established:
  - "the dead types a deleted module leaves in a shared file go in the same commit (knip ratchet)"

duration: about 90min
completed: 2026-12-07
---

# Phase 94 Plan 30: Delete the Humble TypeScript Summary

**The Humble TS services, oracle, secret store and ten store mirrors are gone behind a green `humbleServices` gate; the config mirror, the common suites and the fixtures survive, and every guard follows by exactly what was deleted.**

## What was done

- **Task 1 (tracer, `b2e393585` red then `b269e6874` green).** `describe('humbleServices')` was committed red (71 failing cases: every deleted path still present, the kept paths absent, the identifiers still named). One commit then deleted 92 files (about 32k lines): `src/backend/humble/`, the Humble oracle with the HAR converter, `testHumble.ts`, the sidecar secret store and its suite, the vault's Humble slots. It moved the five common suites, the literal scan and the `humbleConfigStore` factory, removed `HumbleServices` from `services/types.ts` and `testServices.ts`, and the `createHumbleServices` and secret-store construction from `bootstrap.ts`. The describe forbids `createHumbleServices`, `HumbleUser`, `createHumbleLibrary`, `HumbleSecretStore`, `SidecarHumbleSecretStore` and `runHumbleValidation` under `src/backend` and keeps the ten `store_cache/humble_*` storeTable rows.
- **Task 2 (`567213eb0`).** `isPackagedSidecar.ts` lost its `humbleRunValidation` and `humbleFlowRegistration` references; the `node:sea unavailable` wording its suite pins stays. The module stays: `devSecretVault.ts` and `bootstrap.ts` import it.
- The renderer is untouched: `git diff main -- src/frontend` is empty (branch is main).

## Guard movements (each carries a comment naming 94-30)

| Guard | Move |
| --- | --- |
| diPhaseGates OWNED_66_3 | 19 to 14 (five humble files), title and length assertion |
| diPhaseGates `66.1 stores modules` | finds 10 to 9, floor 11 to 10 |
| storeKinds MIN_CONSTRUCTIONS | 39 to 29 (ten CacheStores); the ten leave EXPECTED_KINDS and join the "no TS construction, stays a row" cases |
| storeTable EXPECTED_KINDS floor | 39 to 29 |
| nativeChannelOwnership BACKEND_FILES_FLOOR | 502 to 484 (19 files deleted, one added, measured 496) |
| bootstrap.test BootServices | thirty-eight to thirty-seven fields (`humble` leaves) |
| plainTextInterpolationCensus | 12 files / 26 plain to 11 / 22 (expirationAlerts.ts entry) |
| storeMirrorSchedule | `DELETED_IN_PHASE_94` (ten stores) plus two cases; `humbleConfigStore: 92` kept and asserted registered |
| electronReachLedger | the three `src/backend/humble/` lines out; the 225 visited-files floor untouched |
| testContainment, loginWindowSeamPredicateRemoved, seamBranchParity | phantom suite, humble root and humble site dropped |
| backendDiCeilings | humble.json deleted, sidecar.json entry dropped, flows-4 devSecretVault count unchanged (2) |
| cacheFamily / userStateFamily | ten rows added to NO_TS_STORE |
| steamLibShimSchedule / steamServicesShimSchedule | `steamLibraryGames` row deleted (deletedBy 94, its file is gone); two `usedBy` lists lose their humble files |
| bootSourceShape | the stores-module list names `stores/humbleConfigStore.ts` in place of `humble/stores.ts` |

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The storeTable fixture named in the plan does not exist**
- **Found during:** Task 1
- **Issue:** the plan lists `src/backend/stores/__tests__/fixtures/storeTable.json`; the table is `src/common/types/ipc/storeTable.json`, generated by `meta/genStoreTable.ts`.
- **Fix:** the ten rows moved to `EXTRA_ROWS` in `meta/genStoreTable.ts` (kinds kept: eight user-state, `humble_sync` and `humble_steam_appid` cache); regenerating with the script left `storeTable.json` byte-identical.
- **Files modified:** meta/genStoreTable.ts
- **Commit:** b269e6874

**2. [Rule 3 - Blocking] devSecretVault.ts had no other slots**
- **Found during:** Task 1
- **Issue:** the plan says the vault "keeps its other slots", but its `VaultSlot` set was only the two Humble slots (86 removed the rest). Removing the Humble store left the slot read/write/wipe machinery dead.
- **Fix:** kept the guardrails, the file creation and the receipt, returned `{ path }`, deleted the machinery and the suite's slot cases (round trip, read line, wipe lines). The two bootstrap-wiring cases now assert the receipt lines and that no Humble services or store are built.
- **Files modified:** src/backend/sidecar/devSecretVault.ts, its test, bootstrap.ts
- **Commit:** b269e6874

**3. [Rule 3 - Blocking] meta/captureShellScrollback.ts read the deleted user.ts at module load**
- **Found during:** full Meta run (the suite failed to load with ENOENT)
- **Fix:** it reads `COOKIE_POLL_INTERVAL` (1500 ms) from `gamelib-humble/src/user/login.rs` by source text; `assertRepoRoot` names that file; its suite's T9 case uses `refreshLibrary` (94-29 had already removed `humbleStartLogin` from LONG_RUNNING_CHANNELS, so that case could not have passed) and T10 names the new path.
- **Files modified:** meta/captureShellScrollback.ts, meta/__tests__/captureShellScrollback.test.ts
- **Commit:** b269e6874

**4. [Rule 3 - Blocking] Guard suites the plan did not name broke with the deletion**
- storeKinds, storeTable, cacheFamily, userStateFamily, createStores (one new case), bootSourceShape, bootstrap.test, nativeChannelOwnership, seamBranchParity, plainTextInterpolationCensus, humbleShortcutsShimSchedule (login-seam and user-agent caller lists), steamLibShimSchedule, steamServicesShimSchedule, and meta/knip-baseline.txt. Each moved by exactly what was deleted (table above).

**5. [Rule 2 - Missing critical] Dead shared types removed**
- `AdapterResult`, `HumbleOrderCacheEntry`, `HumbleValidationEndpointResult` and `HumbleValidationReport` in `src/common/types/humble.ts` lost their last users with the deletion; knip's ratchet would have failed. Removed in the same commit. The baseline line `Humble.humbleRunValidation` (left by 94-29) was removed too.

**Total deviations:** 5, all Rule 2 or 3; none changes the plan's goal.

## Known Stubs

None.

## Threat Flags

None. T-94-58 (stranded readers) is covered by the red-then-green describe, codecheck and the full Backend and Meta run; T-94-65 (guard edits) by moving each floor by the measured deletion with a comment naming this plan.

## Deferred and out-of-scope findings

- `src/backend/sidecar/keyringTokenStore.ts` and `tokenStoreTypes.ts` now have no non-test importer (the Humble secret store was the last). Their schedule rows still say deletedBy 94. Not in this plan; a later plan or todo should delete them or reschedule.
- `pnpm find-deadcode` still reports two findings that were not caused here (no importer at HEAD): `createRustLoginWindowSeam` in loginSeamRegistration.ts and `RustVerdictAnswer` in signInProbe/pass.ts.
- `pnpm backend-di-ceilings` fails only on the known GameStatus.progressRounding.test.tsx violation.
- Known and unchanged: gamelib-humble `golden_app_id_resolver` capture check, the clippy findings, cargoFeatures Cargo.lock pin, and the two steam schedule `deletedBy` planted-fixture tests.
- Failing in the full run and not touched by this plan (frontend files under another session's edits): `meta/__tests__/genI18nGateScope.test.ts` A-17 (`downloadProgressDisplay.ts` missing from i18nForkTouchedFiles.json) and `hardcodedStringGate` (three `[Library]` log strings in `src/frontend/state/initStateSubscriptions.ts`).
- WINDOWS.md: no entry owed (no stub, skipped test or unrun verify).

## Verification run

- Plan verify jest set: green except the two known steam schedule tests. Full `Backend Meta Common Preload` jest: 691 suites passed, 5 failed (the four known or out-of-scope above plus cargoFeatures).
- `pnpm codecheck`: clean. `pnpm lint`: exit 0. `npx prettier --check` over every file written (none prettier-ignored): clean.
- Acceptance greps: `src/backend/humble` absent, five common suites, secret store absent, `DELETED_IN_PHASE_94` x6, `humbleConfigStore: 92` x1, zero `'src/backend/humble/` lines in the two ledgers, zero humble roots or shard entries, `humbleOracle/literalScan` x0 with the new path present, `humbleRunValidation` x0 in isPackagedSidecar.ts, empty frontend diff.

## Self-Check: PASSED

- FOUND: src/backend/stores/humbleConfigStore.ts, src/backend/testUtils/humbleFixtureScan/literalScan.ts, src/common/humble/__tests__ (5 suites)
- MISSING as intended: src/backend/humble, src/backend/testUtils/humbleOracle, src/backend/testUtils/testHumble.ts, src/backend/sidecar/humbleSecretStore.ts, meta/backendDiCeilings/humble.json
- Commits: b2e393585, b269e6874, 567213eb0 are ancestors of HEAD
