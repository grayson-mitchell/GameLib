---
phase: 99-sidecar-deletion
plan: 08
subsystem: testing
tags: [jest, meta-project, source-gates, tauri, test-move, knip]

requires:
  - phase: 99-05
    provides: meta/testUtils/fakeHomeProfile.ts, meta/__tests__/fixtures/indexed.ts, src/common/testUtils/stripSourceComments.ts
provides:
  - 25 shell, package-config and release-workflow gates running in the Meta jest project
  - meta/testUtils/tauriShellSource.ts and meta/testUtils/rustQuoteBalance.ts at their final home
  - meta/__tests__/helpers/defined.ts and meta/__tests__/helpers/workflowSteps.ts
affects: [99-09, 99-12, 99-13, 99-15]

estimate_ref: 80000
actuals:
  tokens: 12152
  tasks: 3
  commits: 3
plan_head_before: 7b98621a5da79b455a74fbf4636e3cd35a1114aa
plan_head_after: 5beac9e9e1386322f81e8e926529187ec254e345

tech-stack:
  added: []
  patterns:
    - 'A meta/ file imports src/common by relative path; knip does not resolve the common/ alias from meta/'
    - 'A meta/ test that spawns a shell uses createFakeHomeProfile(); Meta has no jest-wide HOME containment'

key-files:
  created:
    - meta/testUtils/tauriShellSource.ts
    - meta/testUtils/rustQuoteBalance.ts
    - meta/__tests__/helpers/defined.ts
    - meta/__tests__/helpers/workflowSteps.ts
    - meta/__tests__/tauriShellSource.test.ts
  modified:
    - src/backend/__tests__/steamLibPortComplete.test.ts
    - src/backend/__tests__/e2eSurfaceGone.test.ts
    - src/frontend/screens/WebView/__tests__/humbleLoginChromeCss.test.ts
    - meta/trayIconVariants.ts
    - src-tauri/src/main.rs
    - src-tauri/src/art_scheme.rs
    - src-tauri/src/single_instance/windows_protocol.rs
    - src-tauri/crates/README.md

moved:
  - src/backend/testUtils/tauriShellSource.ts
  - src/backend/testUtils/rustQuoteBalance.ts
  - src/backend/__tests__/helpers/defined.ts
  - src/backend/__tests__/helpers/workflowSteps.ts
  - src/backend/__tests__/releaseWorkflow.test.ts
  - src/backend/__tests__/runnersOnedirWorkflow.test.ts
  - src/backend/__tests__/tauriConf.test.ts
  - src/backend/__tests__/packagingConfig.test.ts
  - src/backend/__tests__/signMachOResources.test.ts
  - src/backend/__tests__/trayIconAssets.test.ts
  - src/backend/__tests__/tauriWindowConfig.test.ts
  - src/backend/__tests__/capabilitiesDefault.test.ts
  - src/backend/__tests__/cargoFeatures.test.ts
  - src/backend/__tests__/tauriShellSource.test.ts
  - src/backend/__tests__/longRunningChannels.test.ts
  - src/backend/__tests__/quitTeardownWiring.test.ts
  - src/backend/__tests__/loginChromeCssInjection.test.ts
  - src/backend/__tests__/macosEpicEmbedSource.test.ts
  - src/backend/__tests__/macosEpicEmbedDiagPersistence.test.ts
  - src/backend/__tests__/keyringDiagPersistence.test.ts
  - src/backend/__tests__/shellDiagPersistence.test.ts
  - src/backend/__tests__/shellLogCategoryOnly.test.ts
  - src/backend/__tests__/windowsDeepLinkSuppression.test.ts
  - src/backend/__tests__/dialogOptionForwarding.test.ts
  - src/backend/__tests__/dummyStoreHarnessContainment.test.ts
  - src/backend/__tests__/depotChannelParity.test.ts
  - src/backend/__tests__/safetyChannelParity.test.ts
  - src/backend/__tests__/shortcutsChannelParity.test.ts
  - src/backend/__tests__/steamPollChannelParity.test.ts

key-decisions:
  - 'runStepScript spawns workflow steps under a fresh fake HOME profile, replacing the containment the Backend project gave them'
  - 'src/common is imported by relative path from the moved tests, not by the common/ alias the plan named'
  - 'The sidecarBackendAbsent SURVIVORS list is left unedited, as its own comment says; 99-15 replaces it'

requirements-completed: [RET-03]

coverage:
  - id: D1
    description: 'The 25 batch A tests run in the Meta project with baseline case counts, less the C8 case'
    requirement: RET-03
    verification:
      - kind: unit
        ref: 'pnpm exec jest --selectProjects Meta (120 suites passed, 2 skipped; 3662 tests passed, 28 skipped)'
        status: pass
    human_judgment: false
  - id: D2
    description: 'The raw-reader guards in tauriShellSource.test.ts still refuse a new reader of main.rs'
    requirement: RET-03
    verification:
      - kind: unit
        ref: 'planted meta/__tests__ file: both guards failed (2 failed, 305 passed); plant removed'
        status: pass
    human_judgment: false
  - id: D3
    description: 'Type check, dead-code ratchet, lint and the Backend project stay green'
    verification:
      - kind: other
        ref: 'pnpm codecheck; pnpm find-deadcode; pnpm lint, then eslint over the changed meta files after the last import-path edit; jest --selectProjects Backend (95 suites, 3925 passed, 1 skipped)'
        status: pass
    human_judgment: false

duration: 50min
completed: 2026-12-23
status: complete
---

# Phase 99 Plan 08: Batch A test move Summary

**The 25 tests that guard the Rust shell, the package config and the release workflow now run in the Meta project, with 824 of their 825 baseline cases and one case removed with its subject.**

## Performance

- **Duration:** about 50 min
- **Started:** 2026-12-23T09:01:03Z
- **Completed:** 2026-12-23T09:50:33Z
- **Tasks:** 3
- **Files:** 37 changed (29 renames, 8 edits)

## Task Commits

1. **Task 1: packaging and release tests** - `b05e3d48bc`
2. **Task 2: shell source gates** - `b14d1dfb6d`
3. **Task 3: diagnostics and channel parity tests** - `5beac9e9e1`

## Case counts (D-06 ledger)

Each file's count is the baseline row before and the Meta run after.

| File | Before | After |
|------|--------|-------|
| releaseWorkflow | 114 | 114 |
| runnersOnedirWorkflow | 47 | 47 |
| tauriConf | 56 | 56 |
| packagingConfig | 46 | 46 |
| signMachOResources | 38 | 38 |
| trayIconAssets | 10 | 10 |
| tauriWindowConfig | 11 | 11 |
| capabilitiesDefault | 12 | 12 |
| cargoFeatures | 25 | 25 |
| tauriShellSource | 307 | 307 |
| longRunningChannels | 18 | 18 |
| quitTeardownWiring | 6 | **5** |
| loginChromeCssInjection | 13 | 13 |
| macosEpicEmbedSource | 15 | 15 |
| macosEpicEmbedDiagPersistence | 7 | 7 |
| keyringDiagPersistence | 18 | 18 |
| shellDiagPersistence | 2 | 2 |
| shellLogCategoryOnly | 45 | 45 |
| windowsDeepLinkSuppression | 5 | 5 |
| dialogOptionForwarding | 14 | 14 |
| dummyStoreHarnessContainment | 6 | 6 |
| depotChannelParity | 3 | 3 |
| safetyChannelParity | 3 | 3 |
| shortcutsChannelParity | 2 | 2 |
| steamPollChannelParity | 2 | 2 |
| **Total** | **825** | **824** |

**Removed case:** `quitTeardownWiring` C8, "raw source -- the exact phrase does not appear outside a line documenting its own supersession". It only looks for a stale comment inside `src/backend`, which 99-13 deletes. `BACKEND_SRC_DIR` and `listTsFilesRecursive` went with it.

Test files under `__tests__`: `src/backend` 120 to 95, `meta` 97 to 122. Only the Meta and Backend projects were run; Common, Frontend, Preload and Relay were not.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `tauriConf` also imports `helpers/workflowSteps`**
- **Found during:** Task 1
- **Issue:** The plan moves the helper in Task 1 and `tauriConf` in Task 2, and names a temporary re-export for `defined` only.
- **Fix:** A second temporary re-export for `workflowSteps`; both deleted in Task 2.
- **Committed in:** `b05e3d48bc`, `b14d1dfb6d`

**2. [Rule 2 - Missing critical] Workflow steps lost HOME containment**
- **Found during:** Task 1
- **Issue:** `runStepScript` runs real workflow `run:` blocks in bash with `process.env`. The Backend project redirected HOME for every suite; the Meta project does not.
- **Fix:** `runStepScript` now spawns under `createFakeHomeProfile()` and disposes it. No assertion changed.
- **Files modified:** `meta/__tests__/helpers/workflowSteps.ts`
- **Committed in:** `b05e3d48bc`

**3. [Rule 3 - Blocking] `common/...` imports fail the knip ratchet**
- **Found during:** Task 3
- **Issue:** Jest resolves the alias from `meta/`, knip does not: 13 `unlisted` findings and one false unused export (`normalizeSourceWhitespace`). The ratchet is red at `b14d1dfb6d` and green at `5beac9e9e1`.
- **Fix:** `'../../src/common/...'`, the form `sidecarBackendAbsent` already uses.
- **Committed in:** `5beac9e9e1`

**4. [Rule 3 - Blocking] References to moved files outside the batch**
- **Found during:** Task 2
- **Issue:** `steamLibPortComplete` exempts `tauriShellSource.test.ts` by path and scans `meta/`, so the old entry no longer matched. `e2eSurfaceGone` plants the old path, and comments named old paths.
- **Fix:** Repointed all of them; comment-only changes in the three Rust files (`rustfmt --check` on `main.rs` passes, no cargo build run).
- **Committed in:** `b14d1dfb6d`

**5. [Verify command defect] Task 2 old-path grep cannot be empty**
- `meta/__tests__/sidecarBackendAbsent.test.ts:35` lists `src/backend/testUtils/tauriShellSource.ts`. That file's comment says plans that move files do not edit the list. It is the one remaining hit; the list only bounds what may exist, so a missing file passes.

**Not run:** `graphify update .`. This worktree has no `graphify-out/`, so a graph built here would be discarded with it. Run it on main after the merge.

**Total deviations:** 4 auto-fixed, 1 verify-command defect. No assertion weakened.

## Issues Encountered

- `shimAbiGate` failed 7 cases in the full Meta run made beside the Backend run, and passed 7 of 7 alone and in the later full Meta run.
- Restoring three unrelated tests that an import rewrite had caught ran the repo's `.husky/post-checkout` hook (`pnpm i` and the helper-binary download) in this worktree. No tracked file changed, and the three restored files are untouched by this plan.

## Known Stubs

None.

## Notes for the orchestrator and later plans

- **Merge with 99-12:** `steamLibPortComplete.test.ts` has one changed `EXEMPT` line. Keep `meta/__tests__/tauriShellSource.test.ts`.
- **Merge with 99-09:** `e2eSurfaceGone.test.ts` has one changed path string.
- **99-09 to 99-12:** use relative paths for `src/common` in moved tests, or `pnpm find-deadcode` fails.
- **99-13:** `meta/__tests__/signMachOResources.test.ts` uses `src/backend` as its example subdirectory in `resolveEntitlementsPath`.

## User Setup Required

None.

## Next Phase Readiness

Batch A is out of `src/backend`. None of the four helpers is left there.

## Self-Check: PASSED

The key new files and this summary exist, and commits `b05e3d48bc`, `b14d1dfb6d` and `5beac9e9e1` are ancestors of HEAD. `STATE.md`, `state.json` and `ROADMAP.md` are unchanged.

---
*Phase: 99-sidecar-deletion*
*Completed: 2026-12-23*
