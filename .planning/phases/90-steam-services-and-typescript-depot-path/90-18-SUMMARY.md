---
phase: 90-steam-services-and-typescript-depot-path
plan: 18
subsystem: steam
tags: [typescript, steam, refresh, auth-trigger, session-shim, oracle-retirement]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-17 the sidecar on the session shim (the Refresh oracle family already retired); 90-16 the steamsvc shims and session shim; 90-14 and 90-10 the Rust trigger and Refresh (gamelib-steamsvc, golden/trigger, golden/refresh); 90-13 the bridgeRootByApp carry-over
provides:
  - SteamLibraryManager.refresh() is one steamsvc_refresh call (roots and in-flight set built in TS) plus the fail-soft bridge launch-target backfill
  - steamSession.authTrigger is a two-call shim over steamsvc_note_auth_trigger / steamsvc_note_refresh_trigger; the refreshLibrary dispatch awaits the arm before the fan-out
  - the TS Refresh (library/refresh.ts, rustRefresh.ts, macSteamPathFlag.ts), authTrigger.ts, the steamlibApplyRefresh shim and getLogonFailure deleted
  - the P-13 no-live-run window closed: the sidecar holds no Steam session, sign-in, token or trigger policy
affects: [90-19, 90-20]

status: complete
commits: 3
plan_head_before: 89b3408caccbdef52a15f640015206b3f18a10a1
plan_head_after: c4284b50784c0ae6a638138621ab3d8e1be04650
actuals:
  tokens: 12000
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "A shim whose Rust call is a gate the next step depends on is awaited, and a failure of that call warns and resolves: a failed arm means a deferred Steam Refresh, never a failed refresh of another store"
    - "A retired oracle keeps only the committed case ids, the floor and the manifest guard; the goldens stay for the Rust replay"

key-files:
  created:
    - src/backend/storeManagers/steam/session/refreshShim.ts
    - src/backend/storeManagers/steam/session/authTriggerShim.ts
    - src/backend/storeManagers/steam/session/__tests__/refreshShim.test.ts
    - src/backend/storeManagers/steam/session/__tests__/authTriggerShim.test.ts
  modified:
    - src/backend/storeManagers/steam/library/index.ts
    - src/backend/storeManagers/steam/library/installReconcile.ts
    - src/backend/storeManagers/steam/moveNative.ts
    - src/backend/storeManagers/steam/mirror/libraryShims.ts
    - src/backend/storeManagers/steam/session/sessionShim.ts
    - src/backend/storeManagers/steam/session/steamsvcShims.ts
    - src/backend/services/types.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/sidecar/steamFlowRegistration.ts
    - src/backend/testUtils/testSteamSession.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/steamLibShimSchedule.test.ts
  deleted:
    - src/backend/storeManagers/steam/library/refresh.ts
    - src/backend/storeManagers/steam/library/rustRefresh.ts
    - src/backend/storeManagers/steam/library/macSteamPathFlag.ts
    - src/backend/storeManagers/steam/authTrigger.ts

key-decisions:
  - "refreshThroughRust builds bridgeRootByApp from the library ids, the numeric suffix of every ready per-game bottle and the app id of every appmanifest_<id>.acf a ready bridge bottle holds, so an app a Refresh inserts (not yet in the library) is still attributed to its bottle (90-10, 90-13 carry-over)"
  - "buildRefreshRoots is not exported (the plan listed it as a row): nothing but refreshThroughRust names it, so a usedBy row could not be satisfied; its roots are asserted through the one steamsvc_refresh call"
  - "noteRefreshTrigger is awaited but never rejects: a failed arm (a transport error, or a renderer origin over the 64-character wire bound) warns with the error class and resolves, so Rust defers the Steam Refresh and no other store's refresh fails"
  - "getLogonFailure and the shim's logonFailure state are deleted with their only caller (library/refresh.ts); the acquire reply's logonFailure is left unread"
  - "The bridge backfill runs after the Rust apply, not before (P-03, todo 2026-12-02-steam-bridge-launch-target-backfill-runs-after-refresh-apply); it leases acquireOpenAuthenticated('user-refresh') and skips when no session is open"
  - "steamLibPortComplete's schedule-reader floor goes 26 to 25: deleting the steamlibApplyRefresh row with its last caller is the one legitimate way the count falls"

patterns-established:
  - "The refreshLibrary dispatch is the one place the Steam trigger is armed; everything about which runner or origin may grant a logon is Rust's (golden/trigger)"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "SC1 / P-02: SteamLibraryManager.refresh() makes one steamsvc_refresh call with the TS-only roots and in-flight set, then runs the bridge launch-target backfill over an open-session lease when bridgeAppIds is non-empty (fail-soft, lease released in finally)"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "session/__tests__/refreshShim.test.ts (the roots sent for each host shape, the reply returned, a rejection propagating, a malformed reply throwing, and refresh--bridge-bottle-backfill's recorded backfill leg replayed in order with the launch target recorded and the lease released)"
        status: pass
      - kind: command
        ref: "grep -c steamsvcRefresh session/refreshShim.ts (2: the import and the one call); grep -c 'steamcm_refresh|RUST_STEAMCM_REFRESH' (0)"
        status: pass
    human_judgment: true
  - id: D2
    description: "Pitfall 2 / T-90-55: handleRefreshLibrary awaits steamsvc_note_refresh_trigger(rawRunner, rawOrigin) before the fan-out, so the grant it arms is consumed by the Rust Refresh it triggers; the arm is sent for every dispatch shape and Rust arms nothing for a named non-Steam runner"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "sidecar/__tests__/steamFlows.test.ts (five dispatch shapes each send one arm with the raw runner and origin, and no manager's refresh() starts before it settles; a failed arm never fails the refresh); skeletonFlows.test.ts Test 1 (arm answered, then exactly one steamsvc_refresh, no steamcm_refresh or steamlib_apply_refresh from the sidecar)"
        status: pass
      - kind: command
        ref: "grep -c 'await deps.steamSession.authTrigger.noteRefreshTrigger' src/backend/sidecar/steamFlowRegistration.ts (1)"
        status: pass
    human_judgment: false
  - id: D3
    description: "D-10: steamSession.authTrigger is a shim (noteSteamAuthTrigger fire-and-forget with a warning on failure, noteRefreshTrigger awaited); authTrigger.ts is deleted; the boot step and the test session build the shim"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "session/__tests__/authTriggerShim.test.ts (each trigger sent and returned at once, a rejection warns with the class name only, the refresh note resolves only once Rust answers and sends the raw runner and origin as the wire carries them)"
        status: pass
      - kind: command
        ref: "test ! -e src/backend/storeManagers/steam/authTrigger.ts; pnpm codecheck"
        status: pass
    human_judgment: false
  - id: D4
    description: "D-17: library/refresh.ts, rustRefresh.ts and macSteamPathFlag.ts are deleted, refreshInstallState lives in installReconcile.ts, the steamlibApplyRefresh shim and its row are deleted, steamlibReconcile's usedBy drops rustRefresh.ts"
    requirement: "STM-02"
    verification:
      - kind: command
        ref: "for f in library/refresh library/rustRefresh library/macSteamPathFlag authTrigger; do test ! -e src/backend/storeManagers/steam/$f.ts; done && ! git grep -n steamlibApplyRefresh -- 'src/*.ts' ':!*__tests__*'"
        status: pass
      - kind: unit
        ref: "steamServicesShimSchedule.test.ts, steamLibShimSchedule.test.ts, steamLibPortComplete.test.ts (rustRefresh.ts and refresh.ts census rows now 'deleted'), steamAuthSessionPolicy.test.ts, diPhaseGates.test.ts"
        status: pass
    human_judgment: false
  - id: D5
    description: "Task 3: the trigger oracle family is retired (the refresh family was retired in 90-17), goldens and MANIFEST files untouched; the P-13 line is out of STATE.md Blockers/Concerns"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcTrigger.oracle.test.ts (40 cases retired, manifest and floor in compare mode); steamSvcRefresh.oracle.test.ts (42, already retired)"
        status: pass
      - kind: command
        ref: "git diff plan_head_before..HEAD --stat -- src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden (no change); the awk/grep over STATE.md Blockers/Concerns for 'No-live-run window (P-13)' counts 0"
        status: pass
    human_judgment: false
---

# Phase 90 Plan 18: Refresh and the auth trigger on Rust, the TypeScript Refresh deleted Summary

**A Steam Refresh from the manager is now one `steamsvc_refresh` call plus the bridge-only backfill, the auth trigger is a two-call shim over Rust state, and `library/refresh.ts`, `rustRefresh.ts`, `macSteamPathFlag.ts` and `authTrigger.ts` (about 3,800 lines with their tests) are deleted.**

## Performance

- **Duration:** 20 min
- **Started:** 2026-12-02T09:58:58Z
- **Completed:** 2026-12-02T10:19Z
- **Tasks:** 3
- **Files:** 46 changed across three commits (1,089 insertions, 3,827 deletions)

## Accomplishments

- `session/refreshShim.ts`: `refreshThroughRust(deps)` builds the P-04 roots (native root, Phase 17 bottle `steamapps` when provisioned, every ready bridge bottle with its `steamapps`, and `bridgeRootByApp`) and the in-flight set, sends one `steamsvc_refresh`, returns the `ExecResult` (null for a refusal or deferral), then, when `bridgeAppIds` is non-empty, leases `acquireOpenAuthenticated('user-refresh')` and runs `backfillBridgeLaunchTargets` fail-soft with the lease released in `finally`. A rejection from Rust propagates; a malformed reply throws. `SteamLibraryManager.refresh()` is that one call.
- `session/authTriggerShim.ts`: `createAuthTriggerShim(rust)` gives `noteSteamAuthTrigger` (fire-and-forget, warns with the trigger and error class only) and `noteRefreshTrigger` (awaited). `ManagerDeps.steamSession.authTrigger` is typed as its return; the `steam-session-state` boot step and `createTestSteamSession(rustInvoke?)` build it.
- `handleRefreshLibrary` awaits the arm before the single-runner branch (every dispatch shape, including the `null` a Tauri transport sends for an absent runner).
- Deleted: the four TS modules, the `steamlibApplyRefresh` shim and its row, `getLogonFailure`, and the tests that exercised only them (`authTrigger`, `library.refresh`, `library.refresh.rust`, `library.rustRefresh`, `library.macSteamRefresh`, `macSteamPathFlag`). `refreshInstallState` moved to `installReconcile.ts`.
- The trigger oracle family (40 cases) is retired through `retiredCases`; the refresh family (42) was retired in 90-17 and verified, not redone. Goldens and MANIFEST files are unchanged.
- The P-13 line is out of STATE.md Blockers/Concerns.

## Task Commits

1. **Task 1 (tracer):** `4ad07e94b` feat(90-18): SteamLibraryManager.refresh() is one steamsvc_refresh call plus the bridge backfill
2. **Task 2:** `7fcd36862` feat(90-18): the auth trigger is a Rust-state shim and the TypeScript Refresh is deleted (carries the trigger oracle retirement, which could not be separated: `authTrigger.ts` is deleted here and the oracle imported it)
3. **Task 3:** `c4284b507` docs(90-18): close the P-13 no-live-run window

The tracer gate ran with `human_verify_mode` at its default and an automated-only `<verify>`: `refreshShim.test.ts`, `steamServicesShimSchedule.test.ts` and `pnpm codecheck` were re-run end to end on the proven slice and passed before the trigger and deletion expansion.

## Decisions Made

See `key-decisions`. For 90-19 and 90-20: the schedule rows `steamsvcNoteAuthTrigger`, `steamsvcNoteRefreshTrigger` and `steamsvcRefresh` are wired (their `usedBy` names the shim that calls them); `createAuthTriggerShim`, `noteSteamAuthTrigger`, `noteRefreshTrigger` and `refreshThroughRust` are new rows (98, 90.2, 98, 98). `RUST_STEAMCM_REFRESH` and its zod entry in `rustInvoke.ts` have no TS caller left and remain in the channel table (the Rust op is still there); `steamCmTypes.ts` now types `steamcm_refresh` as `unknown`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The trigger oracle retirement landed in Task 2, not Task 3**
- **Found during:** Task 2
- **Issue:** `steamSvcTrigger.oracle.test.ts` imports `authTrigger.ts`, which Task 2 deletes, so `pnpm codecheck` (Task 2's gate) fails until the oracle is retired.
- **Fix:** Retired the family in Task 2's commit (40 case ids, the floor, the manifest guard). Task 3 is then the STATE.md edit and the full-suite run.
- **Commit:** `7fcd36862`

**2. [Rule 3 - Blocking] `buildRefreshRoots` is not exported**
- **Found during:** Task 1
- **Issue:** The schedule demands an exported survivor be named by exactly its `usedBy` files, and nothing outside `refreshShim.ts` names `buildRefreshRoots`, so the planned row (`usedBy library/index.ts`) cannot be satisfied.
- **Fix:** Kept it module-private and asserted the roots through the one `steamsvc_refresh` call in the tests. No row.
- **Commit:** `4ad07e94b`

**3. [Rule 3 - Blocking] Gates, mocks and tests that named the deleted code**
- **Found during:** the wider jest, `backend-di-ceilings`, `find-deadcode` and lint runs
- **Issue:** `games`, `removeCopies` and `macArchKnownFixRouting` mock `steamsvcShims` with only `steamsvcEnsureClientReady`, so the trigger shim's `steamsvcNoteAuthTrigger` was undefined; `skeletonFlows` booted the production shim over a transport nothing answers, so every `refreshLibrary` hung on the awaited arm; `library.test` and `library.updates.test` armed the old trigger or mocked `library/refresh`; `steamAuthSessionPolicy` and `diPhaseGates` listed the deleted files; `steamLibPortComplete` carried census rows, a `CONVERTED_FILES` entry and a schedule-reader floor of 26 for them; the DI ceiling baseline kept four deleted suites; knip flagged `leaseIdOf`, `listKnownFixMac32AppIds`, `withEmptyPollStatus`, `RefreshResult` and `reconcileInstallState`.
- **Fix:** Each updated to the deletion: plain-function `steamsvcNoteAuthTrigger` mocks (a `jest.fn` is wiped by `resetMocks`); `skeletonFlows` boots a test session for every case but Test 1 (which answers the arm and the Refresh frames and asserts no sidecar-side Refresh work); the policy allow-lists gain `session/refreshShim.ts` (the backfill's open lease) and the launch-path list `session/authTriggerShim.ts`; OWNED_66_3 20 to 19; census rows `rustRefresh.ts` and `refresh.ts` become `deleted`; floor 26 to 25 (see key-decisions); four DI ceiling entries removed; the dead exports removed (`reconcileInstallState` made private, `steamcm_refresh` typed `unknown`).
- **Commit:** `7fcd36862`

### Not done, by design

- No live run. This plan has no human-verify checkpoint (all three tasks are automated) and the orchestrator's live-run gate (SC3 Keychain prompt, live sign-in, sign-out, redeem, guided install) is not a task of this plan. The no-live-run window is closed in code and in STATE.md; the first live Refresh, sign-in and install through the shims belong to the Phase 90 close-out. Nothing here claims they were exercised.
- `RUST_STEAMCM_REFRESH`, its zod entry and the `steamcm_refresh` Rust op are untouched: the channel is in the schema and Rust tables, outside this plan's file list.

## Known Stubs

None. Nothing created here renders a placeholder or an empty value into the UI.

## Threat Flags

None new. T-90-55 (a grant consumed by the wrong Refresh, or armed by a non-Steam runner) is mitigated by the awaited arm before the fan-out and pinned by `steamFlows.test.ts`; the runner and origin gates are Rust's (`golden/trigger`). T-90-56: the roots come from the existing TS resolvers (one added read: `readdirSync` of a ready bridge bottle's `steamapps` for manifest names, errors swallowed, read-only). T-90-57: the backfill is fail-soft with the lease released in `finally`.

## Verification

- `pnpm codecheck`: clean.
- `pnpm lint`: 0 errors (production PASS, tests PASS).
- `pnpm exec jest src/backend src/common meta`: 19,037 passed. Failures are the known pre-existing set only: `steamLibPortComplete` D-30, `humbleFixtureRedaction` and `realCapture`, `valveClient` symlink, `iconGeometry` darwin sips, `rustTestWorkflow` conditional-step. `fakeHomeIsolation` and `runTsSignals` T8 failed once while `pnpm lint` ran concurrently and pass alone (load-sensitive timing, not touched).
- `pnpm backend-di-ceilings`: PASS. `pnpm find-deadcode`: only the three pre-existing findings (`GOLDEN_ROOT`, `RustScript`, `RustSteamSvcChannel`).
- `npx prettier --check` over every changed `.ts` and `.json` path: clean.
- The trigger MANIFEST and golden files are unchanged; the oracles pass in compare mode.

## Issues Encountered

A `git stash` in one of my own commands (a mistake, not a plan step) was refused by the permission layer before it ran; `git stash list` was empty and the working tree was intact.

## Self-Check: PASSED

- Created files exist: `refreshShim.ts`, `authTriggerShim.ts`, both tests, this SUMMARY.
- The four deleted TS modules are absent; no non-test file names `steamlibApplyRefresh`; `await deps.steamSession.authTrigger.noteRefreshTrigger` appears once in `steamFlowRegistration.ts`.
- Commits `4ad07e94b`, `7fcd36862` and `c4284b507` are ancestors of HEAD.
