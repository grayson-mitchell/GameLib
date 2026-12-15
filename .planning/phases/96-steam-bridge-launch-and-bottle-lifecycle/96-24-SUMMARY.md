---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 24
subsystem: steam-bridge
tags: [steam-bridge, helper, deletion, port-complete, oracle, other_session, retirement, todo]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: "96-17/96-21: the launch's readiness machine and Play here answer in Rust, the helper process/spawn/registry/protocol TS deleted, and the retiredCases pattern for a recorder whose TS is gone"
provides:
  - "otherSessionPlaying.ts, steamOfflineMode.ts, steamApiPin.ts, bridgeWaitNotice.ts, playHere.ts and their five tests deleted (SC4, D-02 and its correction)"
  - "steamLaunchPortComplete.test.ts: five DELETED entries (96-24 block) convicting any surviving importer"
  - "steamBridgeOtherSession.oracle.test.ts retired to the retiredCases form (36 case ids, floor 36); goldens and MANIFEST kept for golden_other_session.rs"
  - "A pending todo carrying the steam_api_pin_resolve and steamfiles_read_loginusers_offline_mode channel retirement to 96.4 (D-05)"
affects: [96.4 (retires the two orphaned rustInvoke channels), 96-26 (rewords the steamLibShimSchedule.test.ts comment naming bridgeWaitNotice.ts; knip cleanup of helperRig.ts exports)]

actuals:
  tokens: 60000
  tasks: 2
  commits: 2
plan_head_before: 9a92687dd4c22a86ece82ac5f0ba520001519926
plan_head_after: 65c225df7b860d1b212c4f9115dd0a4ab3e10468
commits: 2

tech-stack:
  added: []
  patterns:
    - "A recorder whose TS is deleted keeps its case-id list, floor and retiredCases call: the goldens stay for the Rust replay and the manifest, floor and folder stay in step"

key-files:
  created:
    - .planning/todos/pending/2026-12-10-retire-steam-api-pin-resolve-and-loginusers-offline-mode-channels.md
  modified:
    - src/backend/__tests__/oracle/steamBridgeOtherSession.oracle.test.ts
    - src/backend/__tests__/steamLaunchShimSchedule.test.ts
    - src/backend/__tests__/steamLaunchPortComplete.test.ts
    - src/backend/host/openExternal.ts
    - src/backend/__tests__/moduleStateCensus.test.ts
    - meta/backendDiCeilings.cjs
  deleted:
    - src/backend/storeManagers/steam/bridge/otherSessionPlaying.ts
    - src/backend/storeManagers/steam/bridge/steamOfflineMode.ts
    - src/backend/storeManagers/steam/bridge/steamApiPin.ts
    - src/backend/storeManagers/steam/bridgeWaitNotice.ts
    - src/backend/storeManagers/steam/playHere.ts
    - their five unit tests

key-decisions:
  - "The backend-file census floor drops 407 -> 402 (moduleStateCensus.test.ts and DEFAULT_MIN_BACKEND_FILES in meta/backendDiCeilings.cjs, kept equal): the plan deletes exactly five non-test backend files and the tree measured 402 after, so the floor tracks a real shrink, not a run turned green"
  - "bridge/bridgeRuntime.ts stays (the DRM signer and overlay runner clones, 97's); the ten shims in session/bridgeShims.ts and bridgeReplies.ts are the only native-helper TS left"

requirements-completed: [STM-04]
---

# Phase 96 Plan 24: The rest of the native-helper TypeScript deleted Summary

The other-session guard and kick, the Steam offline-mode read, the pin resolver, the wait notice and the Play-here handler body are deleted from TypeScript; their behaviour is Rust's and is held to the `other_session` and `helper_ready` goldens, which replay green.

## Pre-deletion check (D-03)

`grep -rln "otherSessionPlaying|steamOfflineMode|steamApiPin|bridgeWaitNotice|playHere|createSteamInstallAppRun|readSteamWantsOfflineMode|createSteamApiPinResolver|answerSteamPlayHere" src meta`, comments intact, listed 20 files before the work. Real importers: the five sources, their five tests, `steamBridgeOtherSession.oracle.test.ts` (retired here) and `steamLaunchShimSchedule.test.ts` (two list rows each, removed). The rest matched by name only and were left: `SteamBridgeSetup.tsx` and its test (i18n keys `otherSessionPlaying*` and `playHere*`, a renderer component unrelated to the deleted modules), `steamBridgeInstallPortComplete.test.ts:384` and `steamInstallHelper.oracle.test.ts` (history comments), `steamLibShimSchedule.test.ts:135` (a comment, 96-26 rewords it), `meta/steamApiPinCdnCheck.cjs` and its two tests (the CDN check script, a different thing), `meta/i18nCatalogPresenceBaseline.json` (i18n keys).

`cargo test -p gamelib-steambridge --test golden_other_session --test golden_helper_ready` ran before the deletion: 8 and 7 passed.

## Tasks

1. **Tracer** (`bb4b031921`): `git rm` of the five sources and five tests; the oracle retired through `retiredCases` with its 36 ids; `bridgeWaitNotice.ts` and `playHere.ts` out of `HANDLE_USERS` and `BRIDGE_AND_BOTTLE_MODULES`; five `DELETED` entries; the `openExternal.ts` comment now says the Rust bridge helper opens `steam://open/main` itself (96-13). The launch-schedule, lib-schedule, services-schedule, port-complete and retired-oracle suites passed (199 tests), `pnpm codecheck` is green.
2. **Todo** (`65c225df7b`): the two channels' retirement written down with `severity: minor`, `platform: any`, `ready: code`; `pnpm planning-gates` 12/12. The files list is condensed to four lines so the three triage keys sit in the first twelve lines (the acceptance grep). The todo notes the Rust helper ports still reach the pin through `depot_dispatch::rpc_steam_api_pin_resolve`, so the handlers go only after the ports call the crate function directly (the plan's text said the helper calls "both functions in process"; the pin one goes through the shell handler).

## Verification

- `pnpm build:sidecar` and `pnpm smoke:sidecar`: PASS.
- `pnpm exec jest src/backend meta`: 679 suites passed, 16,536 tests passed, 71 skipped, 0 failed (final run).
- `ls` of the five deleted sources prints 0; `bridgeRuntime.ts` exists; `bridgeWaitNotice.ts|playHere.ts` count in `steamLaunchShimSchedule.test.ts` is 0.
- `npx prettier --check` over the written test, comment and census files: clean.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Backend-file census floor**
- **Found during:** Task 1, the full backend jest run
- **Issue:** `moduleStateCensus.test.ts` failed ("scanned 402, below the floor of 407"): the tree sat exactly at the floor, so deleting five non-test backend files crossed it. The plan did not list the floor.
- **Fix:** lowered `BACKEND_FILES_FLOOR` (and its `toBeGreaterThanOrEqual`) and `DEFAULT_MIN_BACKEND_FILES` in `meta/backendDiCeilings.cjs` from 407 to 402, with a comment naming the five deleted files, as the floor's own note and 90.1-26 require ("lowered only with a deletion that shrank the tree"). `backendDiCeilings` and `diPhaseGates` suites pass.
- **Files modified:** `src/backend/__tests__/moduleStateCensus.test.ts`, `meta/backendDiCeilings.cjs`
- **Commit:** `bb4b031921`

The DI ceilings JSON and the diPhaseGates counts needed no change beyond the floor; both suites are green.

## Known Stubs

None.

## Threat Flags

None. T-96-57 (mitigate): `golden_other_session` and `golden_helper_ready` ran before the deletion and the oracle keeps its goldens. T-96-59 (mitigate): the triaged todo carries the retirement and `planning-gates` enforces its frontmatter.

## Deferred Issues

`helperRig.ts` lost the `other_session` oracle as an importer, but `steamBridgeSessionMonitor.oracle.test.ts` still imports `captureHelperLogs` from it, so it stays; `advanceUntilSettled` and `scrubHelperText` may now be unused exports, a question for 96-26's knip cleanup. A first full run showed `fakeHomeIsolation.test.ts` failing under load (known flake); it passes alone and in the final run.

## Self-Check: PASSED

- Deleted sources absent: `otherSessionPlaying.ts`, `steamOfflineMode.ts`, `steamApiPin.ts`, `bridgeWaitNotice.ts`, `playHere.ts` (confirmed by the gate's `stays deleted` cases).
- Todo present and gated; commits `bb4b031921` and `65c225df7b` are on the branch.
