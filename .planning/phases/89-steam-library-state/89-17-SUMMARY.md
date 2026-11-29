---
phase: 89-steam-library-state
plan: 17
subsystem: steam-library-state
tags: [typescript, rust, sidecar, shims, mirror, refresh, enrichment, reconcile, boot, bridge-bottles, delete-gate, steam]
status: complete

requires:
  - phase: 89-09
    provides: Owner::reconcile (boot, focus, afterRefresh, restoreLocal), bounded at 10 s, and ReconcileInput.bridge_allowlist
  - phase: 89-12
    provides: the steamlib_apply_refresh, steamlib_apply_enrichment and steamlib_reconcile channels
  - phase: 89-16
    provides: the callAndApply shim pattern, steamLibShimFake and the apply-shim schedule shape
provides:
  - "mirror/libraryShims.ts: steamlibApplyRefresh, steamlibApplyEnrichment, steamlibReconcile (the first two answer through callAndApply / callAndApplyFrame, the reply applied to the mirror before they resolve; steamlibReconcile makes one call per bridge root and bounds a boot pass at 12 s)"
  - "library/installReconcile.ts: reconcileInstallState (focus and restoreLocal, never rejects) and verifyFlippedNative (the arch check for native installs the owner flipped with no live poll)"
  - "ReconcileInput.only and the wire's appIds scope a boot, focus or restore-local pass to the titles one bridge root can hold"
  - "the apply-shim schedule shape grows a callAndApplyFrame variant (row field helper) with planted fixtures; eight apply-shim rows, all deletedBy 90"
  - "steamLibPortComplete: five more forbidden names, five more deleted files, the per-file write rule over nine more converted modules"
affects: [89-18, 89-19, 89-20, 89-21, 90]

actuals:
  tokens: 70000
  tasks: 3
  commits: 4
plan_head_before: 9d3a6ad561b4351f9a2e22fd726fac55968ed994
plan_head_after: 013bdaec1e917d07842f139b21e499394396526b

tech-stack:
  added: []
  patterns:
    - "a shim whose reply carries entries goes through a second helper, callAndApplyFrame: one request, a strict schema parse, then one applyFrame({ rev, full: false, upserts, removed }); the schedule's apply-shim check takes the helper from the row"
    - "one bridge root is one bottle: a TS caller with several per-game bridge bottles makes one reconcile call per root, scoped to the titles that root can hold, instead of one unscoped call"
    - "a bound on an owner call that Rust itself bounds is a race with an unref'd timer cleared in a finally, and the call it abandons is not applied late"
    - "a suite that drove a converted writer scripts the owner's reply (createSteamLibShimFake, routeSteamLib) and asserts the call; the fake keeps a script until it is replaced, so a describe resets the ones it relies on"

key-files:
  created:
    - src/backend/storeManagers/steam/library/installReconcile.ts
    - src/backend/storeManagers/steam/mirror/__tests__/libraryShims.refresh.test.ts
  modified:
    - src/backend/storeManagers/steam/mirror/libraryShims.ts
    - src/backend/storeManagers/steam/library/rustRefresh.ts
    - src/backend/storeManagers/steam/library/refresh.ts
    - src/backend/storeManagers/steam/library/index.ts
    - src/backend/storeManagers/steam/gameMetadata.ts
    - src/backend/storeManagers/steam/games.ts
    - src/backend/utils/schemaStrip.ts
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
    - src-tauri/crates/gamelib-steamlib/src/dispatch.rs
    - src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs
    - src/backend/__tests__/steamLibShimSchedule.test.ts
    - src/backend/__tests__/steamLibPortComplete.test.ts
    - src/backend/__tests__/oracle/steamLibWriteSites.oracle.test.ts
    - meta/backendDiCeilings/storeManagers.steam.json
  deleted:
    - src/backend/storeManagers/steam/library/localLibrary.ts
    - src/backend/storeManagers/steam/__tests__/library.localLibrary.test.ts
    - src/backend/__tests__/oracle/steamLibRefresh.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibReconcile.oracle.test.ts
    - src/backend/__tests__/oracle/steamLibPersist.oracle.test.ts

key-decisions:
  - "The reconcile is called once per bridge root, not once: the Rust pass reads one bridge root, and each new bridge install gets its own per-game bottle, so a single unscoped call would decide every title against one bottle and clear the rest. The TS groups the titles by the bridge root they resolve to; with no bridge bottle (every non-Mac host, and a Mac without one) it is one call, as the plan wrote it. With several, the call carrying the mode's own work (the boot surface, the restore-local push) takes the first group and an afterRefresh call takes each other"
  - "The owner's reconcile gained an optional scope (ReconcileInput.only, the wire's existing appIds field for the other three modes) so the first call of a boot or restore-local pass can be scoped. This is a Rust change in a plan that listed none; the alternative was a boot pass that clears every non-first bridge game and re-installs it a moment later, on every boot"
  - "refreshInstallState stays the exported name callers use (the focus listener, moveNative's injected reconcile); it is reconcileInstallState(deps, 'focus') in a new library/installReconcile.ts, which index.ts, refresh.ts and rustRefresh.ts all import, so none imports another of them (refresh.ts already imports rustRefresh.ts, and restore-local is needed by both)"
  - "Only the boot and focus reconcile run the arch check for flippedNative. An afterRefresh pass over the appIds a Refresh inserted does not: those entries come from Rust's assembler, and the old Refresh never ran the check"
  - "A boot reconcile that times out rejects and init() logs it once and goes on; the abandoned call's late reply is not applied (the owner's own frame for the same pass fills the mirror)"
  - "The mirror, not the store, serves findGameInfo's double-miss path; the store read stays until 89-20 but no longer fills the map"

patterns-established:
  - "a bridge root, not the library, is the unit a reconcile call can be correct about"
  - "a retired oracle case is named by its full id (`write_sites--find-game-info-store-fallback`), the one retiredCases checks against the golden file"

requirements-completed: [STM-01]

coverage:
  - id: D1
    description: "A Refresh result reaches the library only through the owner: the entries and the time go to steamlib_apply_refresh in one call, the reply is the mirror's frame, the TS re-reads no install state and overlays nothing, and it writes neither the library nor the sync store"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/library.rustRefresh.test.ts (applyRustRefreshResult: one call, no store writes, no re-read, refusal propagates)"
        status: pass
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/library.refresh.rust.test.ts and library.macSteamRefresh.test.ts (the apply call carries the entries; a refusal is sync-failed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The reconcile shim sends the roots, the bridge allowlist and the in-flight installs, makes one call per bridge root scoped to its titles, merges the outcomes, and bounds a boot pass at 12 s with no timer left behind"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/mirror/__tests__/libraryShims.refresh.test.ts (13 tests)"
        status: pass
      - kind: integration
        ref: "cargo test -p gamelib-steamlib --test boot_bounds#a_focus_pass_with_an_only_list_diffs_only_those_titles"
        status: pass
    human_judgment: false
  - id: D3
    description: "init() is one boot reconcile through the owner and writes neither store; focus and restore-local are the same call; the arch check runs for a native install the owner flipped with no live poll and not for one with a poll"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/library.test.ts (init() boots through the owner) and steamStartupKeyringDeferral.test.ts"
        status: pass
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/library.macArch.test.ts#E3, E3b, E3c"
        status: pass
      - kind: unit
        ref: "src/backend/storeManagers/steam/__tests__/library.refresh.test.ts (UAT 23 restoreLocal, refreshInstallState roots on macOS)"
        status: pass
    human_judgment: false
  - id: D4
    description: "No non-test Steam module writes the library or its stores except the two Mac arch modules 89-19 converts; the overlay helpers, the local-library module, the art migration and three oracles are deleted with their goldens kept"
    requirement: STM-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/steamLibPortComplete.test.ts (27 tests: five forbidden names, five deleted files, nine more converted modules)"
        status: pass
      - kind: command
        ref: "git grep for steamLibraryStore.set, steamSyncStore.set and libraryState.library.set/delete/clear over non-test src/backend/storeManagers/steam outside macArch.ts, macArchKnownFix.ts and stores.ts: no line (rc 1)"
        status: pass
    human_judgment: false
  - id: D5
    description: "What a reconcile does per root, source and precedence stays pinned by the owner's goldens; a live run of boot, focus and a per-game bridge bottle on a Mac is not done (the no-live-run window, D-14)"
    requirement: STM-01
    verification:
      - kind: integration
        ref: "cargo test -p gamelib-steamlib (golden reconcile 21 cases, golden resume init 4 cases, boot_bounds 7 tests)"
        status: pass
    human_judgment: true
    rationale: "No live run in Phase 89 (A11, D-14); the per-bridge-root grouping is reviewed in the diff and unit-tested with scripted roots, not observed on a Mac with two per-game bridge bottles"

duration: about 3 h
completed: 2026-11-29
---

# Phase 89 Plan 17: The Refresh, enrichment, reconcile and restore-local writers as shims over the owner Summary

**A Refresh result, an enrichment, the boot and focus reconcile and the signed-out restore now reach the Steam library only through the Rust owner (`steamlibApplyRefresh`, `steamlibApplyEnrichment`, `steamlibReconcile`), the TS overlay of live install state, the local-library module and the art migration are gone, and the reconcile makes one call per bridge root so a per-game bridge bottle is never decided against another's.**

## Performance

- **Duration:** about 3 h (the start time was not captured at the start of the run)
- **Tasks:** 3 (a tracer and two auto tasks), 4 commits (the extra one is the Rust scope change)
- **Files:** 2 created, 15 modified, 5 deleted (plus the Rust edits above)

## Accomplishments

- **The tracer.** `applyRustRefreshResult` writes `steam_metadata` under `withPlatformCaptureLock` as before, then sends `result.games` and the time to `steamlibApplyRefresh` and runs one `afterRefresh` reconcile over `needsReconcile`. `overlayLiveInstallState`, `installFieldsFor`, `breadcrumbsOf`, the install re-read and the library/sync store writes are deleted: the stale write-back the overlay patched cannot happen, because the owner merges by field group (T-89-31).
- **The shims.** `callAndApplyFrame` is the second helper in `libraryShims.ts`: one request, a strict parse, one `applyFrame({ rev, full: false, upserts, removed })` (the Refresh also passes its `syncedAt`). `steamlibApplyEnrichment` is a plain `callAndApply`. The three new rows are `deletedBy: 90`.
- **The reconcile.** `steamlibReconcile` gathers the native root, the Phase 17 bottle root (macOS with a provisioned bottle only), the bridge allowlist and `nativeInstallsInFlight`, groups the titles by the bridge root they resolve to (macOS with a ready bridge bottle only) and makes one call per group; a `boot` pass is raced against 12 s (T-89-32).
- **The call sites.** `refreshInstallState` is the `focus` reconcile and then `verifyMacArchGroundTruth` for each flipped native install with no live poll; `restoreLocal` replaces `restoreLocalSteamLibrary` in the four `refresh()` exits and in `failOwned`; `init()` is one boot reconcile (logging a refusal or the bound once), with the cache load, the TS resume surface and `migrateStaleArtUrls` gone; `findGameInfo` no longer fills the map. The 89-16 interim (a fully installed breadcrumb surfaced as resumable at startup) is closed: the owner's boot reconcile clears it.
- **The gates and suites.** The schedule's apply-shim check takes its helper from the row (planted fixtures prove both helpers and the mismatches). `steamLibPortComplete` lists the five deleted files, forbids the five helper names and applies the per-file write rule to nine more modules. The refresh, reconcile and persist oracles are deleted (goldens and manifest rows kept); write_sites retires `find-game-info-store-fallback` and keeps the double-miss case.

## Task Commits

1. **Rust scope change (Rule 2, see Deviations):** `da3f159b1` (feat), the owner's reconcile scoped to a title list for every mode.
2. **Task 1 (tracer): a Refresh result through `steamlibApplyRefresh`, applied to the mirror as one frame, with no TS overlay** - `224b89398` (feat). Tracer gate: `<verify>` (shim, schedule and Refresh suites, codecheck, prettier) re-run green before expanding.
3. **Task 2: enrichment, the focus and boot reconcile, restore-local and the map fill** - `155ca8d11` (feat)
4. **Task 3: the suites, the retired oracles and the delete gate** - `013bdaec1` (test)

**Plan metadata:** the docs commit that follows this file.

## Suites whose assertions moved to shim calls

`library.rustRefresh`, `library.refresh.rust`, `library.macSteamRefresh` (the apply call and a refusal as `sync-failed`), `library.refresh` (UAT 23 restoreLocal, the focus reconcile's roots on a Mac, a refusal survived; the fourteen ACF-driven install-badge cases are the owner's reconcile goldens now), `library.test` (init boots through the owner), `library.macArch` (E3 on a scripted reply, E3b with a live poll, E3c with no flip), `library.installRoot` (`hostInstallPlatform` unit test), `gameMetadata.rust`, `games.test` (rb5 restart through a scripted boot reply; the two map-fill tests), `steamStartupKeyringDeferral`, `skeletonFlows` (Test 1 answers `steamlib_apply_refresh`).

## Decisions Made

See `key-decisions` above. The one a later plan leans on: a scripted `steamlib_reconcile` reply in a suite persists in the fake until replaced, and every suite that mocks `../bridge/allowlist` must give `seedIds` a plain function (resetMocks blanks a `jest.fn`).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical] A reconcile with one bridge root clears every per-game bridge bottle's titles**
- **Found during:** Task 1 (the plan says the shim "gathers `pollRootsFor(deps)`", which takes an `appId` and returns one bridge root)
- **Issue:** the old `refreshInstallState` consulted every ready bridge bottle (`buildBridgeInstalledMap`, attributing each manifest to the bottle `resolveBridgeBottleName` names for that appId). The owner reads one `bridge_steamapps_root`. Every new bridge install has its own per-game bottle, so one unscoped call decides every bridge title against one bottle and clears the rest; with boot now running the diff (A6) that would happen on every start.
- **Fix:** the shim groups titles by their bridge root and calls once per group. To make the call that carries the boot surface or the restore-local push scopable, the owner's reconcile takes an optional title list for every mode (`ReconcileInput.only`; the wire already allowed `appIds`, previously ignored outside `afterRefresh`). One group (the usual case) is one unscoped call, as the plan wrote.
- **Files modified:** `reconcile.rs`, `dispatch.rs`, `boot_bounds.rs` (a scoped, a named and an unscoped focus pass), `libraryShims.ts`
- **Verification:** `cargo test -p gamelib-steamlib` (all pass), `cargo clippy -p gamelib-steamlib --all-targets -D warnings` clean, rustfmt clean on the three files; `libraryShims.refresh.test.ts` pins the per-root calls
- **Commit:** `da3f159b1`, `224b89398`

**2. [Rule 3 - Blocking] A new module, `library/installReconcile.ts`, is not in the plan's file list**
- **Found during:** Task 1
- **Issue:** restore-local is needed by `refresh.ts` (four exits) and `rustRefresh.ts` (`failOwned`), and `refresh.ts` already imports `rustRefresh.ts`; putting it in either makes a cycle. The arch check after a flip is needed by focus, boot and restore-local.
- **Fix:** `reconcileInstallState` and `verifyFlippedNative` live in one small module, listed as a caller of `steamlibReconcile` in the schedule row.
- **Commit:** `224b89398`

**3. [Rule 3 - Blocking] The plan's Task 2 `git grep` also matches Legendary, a comment and the oracle harness**
- **Found during:** Task 2
- **Issue:** `src/backend/storeManagers/legendary/library.ts` has its own `libraryState.library.set(`, `gameUninstall.ts:124` is a comment and `testUtils/steamLibOracle/harness.ts` writes the stores to seed a golden, so the command as written never exits clean.
- **Fix:** the same grep scoped to `src/backend/storeManagers/steam`, non-test, comments excluded, returns no line (rc 1); the `steamLibPortComplete` per-file rule is the standing gate.

**4. [Rule 3 - Blocking] Test and gate fallout outside the plan's file list**
- `meta/backendDiCeilings/storeManagers.steam.json` loses the deleted suite's entry; `src/backend/utils/schemaStrip.ts` loses `invalidPaths` (its only caller was the deleted strip-check, and the knip ratchet flags it); `library.installRoot.test.ts`'s `hostInstallPlatform` case now tests the helper directly (the focus reconcile that stamped the platform is Rust's); `steamLibPortComplete` exempts `golden_reconcile.rs`, which matches the recorded op id `restoreLocalSteamLibrary` as a fixture key.
- **Commit:** `224b89398`, `013bdaec1`

**5. [Rule 3 - Blocking] The four commits are not each independently green**
- The tracer commit's schedule rows name `gameMetadata.ts` and `library/index.ts` as callers, which land in the next commit, so the schedule test fails at `224b89398` alone and passes from `155ca8d11`. The suites a task's changes break could not be fixed task by task without carrying the next task's production code. Every gate is green at HEAD.

**Total deviations:** 5 (1 missing-critical, 4 scoping). **Impact:** deviation 1 changes a Rust crate in a plan that listed none, but it is additive (an optional field, no effect when absent) and is what makes the TS conversion safe for per-game bridge bottles.

## Issues Encountered

- Roughly 18 test files needed the owner double; the recurring snags were `bridgeAllowlist.seedIds` missing from a file's allowlist mock (the reconcile threw inside `reconcileCalls`, was logged and swallowed, and the suite saw zero calls), `defaultSteamPath` missing from a suite's config, a hand-built `game()` that is not schema-valid (a strict reply parse then drops it), and the fake keeping a script across tests.

## Deferred Issues

- `valveClient.test.ts` ("rejects a symlink entry", host unzip), `iconGeometry.oracle.test.ts` and `humbleFixtureRedaction.test.ts` still fail at HEAD as before (deferred-items.md). The 12 `cargo clippy --bin gamelib-shell -D warnings` errors and the generated `ipc_contract.rs` `cargo fmt` finding are unchanged (not run; the `gamelib-steamlib` crate is clean).
- `library/index.ts` `getListOfGames` and `getGameInfo`, and `games.ts` `findGameInfo`, still read `steamLibraryStore`; 89-20 moves the last store readers to the mirror.
- The per-bridge-root grouping and the boot diff are unit-tested but not observed on a Mac with two per-game bridge bottles (A11, D-14); the first live run after 89-20 should include one.

## Known Stubs

None.

## Threat Flags

None. The `appIds` field on `steamlib_reconcile` already existed on the wire (bounded, numeric-validated); scoping the other three modes by it adds no endpoint, auth path or file access.

## Self-Check: PASSED

- Created files exist: `library/installReconcile.ts`, `mirror/__tests__/libraryShims.refresh.test.ts`; deleted: `library/localLibrary.ts`, `library.localLibrary.test.ts` and the three oracle files are absent; `golden/refresh`, `golden/reconcile` and `golden/persist` fixtures remain.
- Commits exist on `main`: `da3f159b1`, `224b89398`, `155ca8d11`, `013bdaec1`; `git rev-list --count 9d3a6ad56..HEAD` is 4.
- Acceptance: `git grep overlayLiveInstallState|installFieldsFor|breadcrumbsOf -- src` returns only `steamLibPortComplete`'s forbidden list; `rustRefresh.ts` holds no `steamLibraryStore.set` or `steamSyncStore.set` (rc 1); no non-test Steam module outside `macArch.ts`, `macArchKnownFix.ts` and `stores.ts` writes the library or its stores; `localLibrary.ts` is gone; `init()` awaits one `steamlibReconcile` in mode `boot`; the three oracle files are gone; `steamLibPortComplete` forbids the five names.
- Plan verification: `pnpm exec jest src/backend/storeManagers/steam src/backend/sidecar src/backend/__tests__ src/backend/testUtils` (432 suites pass; `valveClient`, `iconGeometry.oracle` and `humbleFixtureRedaction` the known failures); `meta/__tests__` backendDiCeilings and steamLineCeiling suites pass; `pnpm codecheck` clean; `pnpm lint` has no error in the files this plan touched; `pnpm find-deadcode` PASS; `npx prettier --check` over every written path clean; `cargo test -p gamelib-steamlib`, `cargo clippy -p gamelib-steamlib --all-targets -D warnings` and rustfmt on the three Rust files pass.
