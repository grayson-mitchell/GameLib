---
phase: 95-steam-bridge-install
plan: 13
subsystem: steam-bridge
tags: [shim-callers, launch-exe, placement, deletion-gate, port-complete, rust, sc4]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: 95-04 the port-complete gate scaffold; 95-09 the Rust launch-exe resolver; 95-10 the Rust place op with its TS shim and narrower; 95-11 the Rust Refresh backfill
provides:
  - the five launch-exe callers resolve through steambridgeResolveLaunchExe and parseResolveLaunchExeReply
  - the three placement callers place through steambridgePlaceShim and parsePlaceShimReply
  - shimGenerate.ts, shimPlacement.ts, their unit test and both oracle runners deleted
  - launchTarget.ts shrunk to resolveBridgeLaunchWorkingDir (deletedBy 96); shimDrmWrapper.ts shrunk to detectDrmWrapper and detectExeSteamDrm (deletedBy 97)
  - steamBridgeInstallPortComplete.test.ts with DELETED_MODULES, DELETED_TESTS, DELETED_ORACLE_RUNNERS, five FORBIDDEN names and two KEPT survivors
affects: [95-14, 95-15, 96, 97]

actuals:
  tokens: 4600
  tasks: 3
  commits: 4
plan_head_before: 92e336bb6521797b21aa110f0a6a0d0313290629
plan_head_after: d3ac2170570bdbec127c86e255f5eeebc00c70d7

tech-stack:
  added: []
  patterns:
    - "A caller that kept a never-throws contract reads a shim through `.then(parseX, parseX)`, so a rejected rustInvoke narrows to the op's own typed failure (no exe, an error status)"
    - "A test that used to drive a deleted TS resolver answers the shim's channel from its transport (`{ exe }`) instead of seeding a stored record the resolver read"

key-files:
  created: []
  modified:
    - src/backend/storeManagers/steam/gameBridgeLaunch.ts
    - src/backend/storeManagers/steam/gameInstallBridge.ts
    - src/backend/storeManagers/steam/uninstallBridge.ts
    - src/backend/storeManagers/steam/bridge/directLaunchBridge.ts
    - src/backend/storeManagers/steam/bridge/bridgeUpdateFollowUps.ts
    - src/backend/storeManagers/steam/bridge/launchTarget.ts
    - src/backend/storeManagers/steam/bridge/shimDrmWrapper.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts
    - src/backend/__tests__/steamAuthSessionPolicy.test.ts
    - src/backend/__tests__/engineWineShimSchedule.test.ts
  deleted:
    - src/backend/storeManagers/steam/bridge/shimGenerate.ts
    - src/backend/storeManagers/steam/bridge/shimPlacement.ts
    - src/backend/storeManagers/steam/bridge/__tests__/shimGenerate.test.ts
    - src/backend/__tests__/oracle/steamBridgeLaunchExe.oracle.test.ts
    - src/backend/__tests__/oracle/steamBridgePlace.oracle.test.ts

key-decisions:
  - "The four caller sites that never threw (gameBridgeLaunch, gameInstallBridge, uninstallBridge, directLaunchBridge) read the shim as `.then(parse, parse)`, not `parse(await shim(...))`: the old resolver and placement never threw into the launch, install or uninstall, and a rejected rustInvoke (`steambridge:not-ready` before boot) would have. bridgeUpdateFollowUps keeps the plain form because its own try/catch already records a rejection in the report"
  - "The `acquireOpenAuthenticated` member row carries `lastCallerDeletedIn: '95-13'` with an empty usedBy: the resolver was its last caller and no other file calls it, so Rule F of steamAuthSessionPolicy.test.ts now allow-lists only the session shim"
  - "The retired oracle runners join DELETED so the gate fails if one comes back, and their goldens stay committed under the place and launch_exe MANIFEST floors, already in KEPT from 95-06"

requirements-completed: []

duration: 60 min
completed: 2026-12-08
---

# Phase 95 Plan 13: Re-point the launch-exe and placement callers, delete the TS placement Summary

**All eight TS call sites reach the two Rust ops through the scheduled shims, `shimGenerate.ts` and `shimPlacement.ts` are deleted, and `launchTarget.ts` and `shimDrmWrapper.ts` hold only what 96 and 97 still import, behind survivor rows with exact `usedBy`.**

## Accomplishments

- Five launch-exe callers (`gameBridgeLaunch.ts` 96, `bridge/directLaunchBridge.ts` 97, `gameInstallBridge.ts` 95.2, `uninstallBridge.ts` and `bridge/bridgeUpdateFollowUps.ts` 95.3) resolve through `steambridgeResolveLaunchExe`, with the offline flag as each passed it (`false` where it passed none).
- Three placement callers (`gameBridgeLaunch.ts`, `gameInstallBridge.ts`, `bridge/bridgeUpdateFollowUps.ts`) place through `steambridgePlaceShim`, the options mapped one to one and the `paths` argument gone.
- `launchTarget.ts` lost the resolver, its PICS helpers and their imports; `containWorkingDir` is module-private and its cases now run through `resolveBridgeLaunchWorkingDir`. `shimDrmWrapper.ts` lost `withDrmWrapper`.
- Schedule: `parseResolveLaunchExeReply` (five callers) and `parsePlaceShimReply` (three callers) dropped `wiredIn`; survivor rows added for `resolveBridgeLaunchWorkingDir` (96), `detectDrmWrapper` and `detectExeSteamDrm` (97); the `refreshThroughRust` row no longer mentions a backfill; `acquireOpenAuthenticated` and `isPublicOnlyEntry` rows follow the files that still name them.
- Port-complete gate: two deleted modules, the deleted unit test, two retired oracle runners, five word-bounded FORBIDDEN names, and `launchTarget.ts` and `shimDrmWrapper.ts` in KEPT. A new test proves each live FORBIDDEN pattern fires on its own name and never on the shim names.

## Importer pass (raw, comments intact, run before any edit)

Method: `grep -w` of each export name over `src` and `meta`, comments and string literals included, then each hit read.

| Export | File | Non-test importers found | Phase | Outcome |
|---|---|---|---|---|
| resolveBridgeLaunchExe | bridge/launchTarget.ts | gameBridgeLaunch.ts; bridge/directLaunchBridge.ts; gameInstallBridge.ts; uninstallBridge.ts; bridge/bridgeUpdateFollowUps.ts (comment mentions: bridgeInstallState.ts, gameBridgeLaunchGate.ts, meta/bridgeCensus.ts) | 96; 97; 95.2; 95.3; 95.3 | matches the plan's five; re-pointed, export deleted |
| resolveBridgeLaunchWorkingDir | bridge/launchTarget.ts | gameBridgeWineLaunch.ts | 96 | kept, survivor row deletedBy 96 |
| containWorkingDir | bridge/launchTarget.ts | none outside the file | | made module-private |
| backfillBridgeLaunchTargets | bridge/launchTarget.ts | none (deleted in 95-11) | | forbidden |
| placeShimForGame | bridge/shimGenerate.ts | gameBridgeLaunch.ts; gameInstallBridge.ts; bridge/bridgeUpdateFollowUps.ts (log-string prefixes in shimOriginals.ts, bridgeScan.ts, shimDrmWrapper.ts; comments elsewhere) | 96; 95.2; 95.3 | matches the plan's three; re-pointed, file deleted |
| placeShimForGameInner | bridge/shimPlacement.ts | bridge/shimGenerate.ts only | | file deleted |
| withDrmWrapper | bridge/shimDrmWrapper.ts | bridge/shimGenerate.ts only | | deleted |
| detectDrmWrapper | bridge/shimDrmWrapper.ts | bridge/drm/drmScanExe.ts (and shimGenerate.ts, deleted) | 97 | kept, survivor row deletedBy 97 |
| detectExeSteamDrm | bridge/shimDrmWrapper.ts | bridge/directLaunchBridge.ts (and shimGenerate.ts, deleted) | 97 | kept, survivor row deletedBy 97 |

No export a 96 or 97 file still imports was deleted (D-06, Pitfall 1). The `placeShimForGame:` hits in `shimOriginals.ts`, `bridgeScan.ts` and `shimDrmWrapper.ts` were log-string prefixes, not calls (see deviation 4).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A rejected shim call must not throw into a never-throws caller**
- **Found during:** Task 1
- **Issue:** the plan's form `parse(await shim(...))` lets a rejected rustInvoke (`steambridge:not-ready` before the shell boots, a Rust error) throw out of `launchBridgeGameBody`, `installBridgeGameLeased` and `uninstallBridgeGame`, which the TS resolver and placement never did.
- **Fix:** those callers (and `directLaunchBridge`'s probe) read `shim(...).then(parseX, parseX)`, the idiom `bridgeReplies.ts` documents; a rejection becomes no exe or `{ status: 'error' }`, handled by the existing branches. `bridgeUpdateFollowUps.ts` keeps the plain form (its try/catch records a rejection).
- **Files modified:** gameBridgeLaunch.ts, gameInstallBridge.ts, uninstallBridge.ts, bridge/directLaunchBridge.ts
- **Commits:** 2866edda7, 0a3e7c45a

**2. [Rule 3 - Blocking] `steamAuthSessionPolicy.test.ts` Rule F still allow-listed two files that no longer call `acquireOpenAuthenticated(`**
- **Found during:** Task 2 (full backend jest)
- **Issue:** the allow-list named `session/refreshShim.ts` (95-11 removed its call) and `bridge/launchTarget.ts` (this plan removed its call); the test failed at HEAD from 95-11 and would have stayed red.
- **Fix:** the list is the session shim alone, with a comment saying why.
- **Files modified:** src/backend/__tests__/steamAuthSessionPolicy.test.ts
- **Commit:** 0a3e7c45a

**3. [Rule 3 - Blocking] `pnpm backend-di-ceilings` failed on stale baselines**
- **Found during:** Task 2
- **Issue:** besides the plan's own `shimGenerate.test.ts` entry and `bridgeUpdateFollowUps.test.ts` (8 to 7), four library tests (`library.test.ts`, `library.installRoot.test.ts`, `library.installedMap.test.ts`, `library.macArch.test.ts`) sat at 14 mocks against a baseline of 14 after 95-11 removed one each, so the shrink rule failed.
- **Fix:** lowered those four to 13 (95-11's carry-over, not from this plan's files).
- **Files modified:** meta/backendDiCeilings/storeManagers.steam.json, storeManagers.steam.macArch.json, storeManagers.steam.bridge.json
- **Commit:** 0a3e7c45a

**4. [Rule 1 - Bug] The forbidden-name scan hit `placeShimForGame:` log prefixes, and rewording two of them broke a golden**
- **Found during:** Task 3, then the final full run
- **Issue:** the gate strips whole-line comments, not strings, and `bridge/bridgeScan.ts` and `bridge/shimOriginals.ts` (kept, not in the plan's file list) carry `placeShimForGame: ...` log prefixes. Rewording them (the first fix, commit 22854438e) broke `steamBridgeWalk.oracle.test.ts`: the importer-512-file-cap golden and the crate's `walk.rs` pin that exact warning text.
- **Fix:** commit d3ac21705 restored both files and made the `placeShimForGame` FORBIDDEN pattern `\bplaceShimForGame\b(?!:)`, so the pinned prefix is not a use while a call, an import or a code mention still convicts; a test pins both sides. `shimDrmWrapper.ts`'s prefixes and caller labels (in this plan's scope, and pinned by nothing) were reworded to `detectExeSteamDrm`.
- **Files modified:** src/backend/__tests__/steamBridgeInstallPortComplete.test.ts, bridge/shimDrmWrapper.ts
- **Commits:** 0a3e7c45a, 22854438e, d3ac21705

**5. [Rule 1 - Bug] `bridgeRemovalSafety.test.ts` failed once the resolver left TS**
- **Found during:** Task 1
- **Issue:** the suite seeded a stored launch target for the real TS resolver; with the resolver in Rust the transport rejected `steambridge_resolve_launch_exe`, the uninstall read "no exe" and called an unexpected channel.
- **Fix:** the harness answers that channel with `{ exe }` inside the seeded install root. The suite is plan-listed in the verify but not in `files_modified`.
- **Commit:** 2866edda7

**6. Commit split.** Tasks 1 and 2 both edit `gameBridgeLaunch.ts`, `gameInstallBridge.ts` and `bridgeUpdateFollowUps.ts`; Task 1's commit carries only their resolver hunks and Task 2's the placement hunks, so each commit builds and tests green on its own.

## Behavior notes (no new decision)

- The install and update callers pass `offline: false`, as the resolver's missing option meant. With Rust's resolver they now take the same source order the launch does (stored target offline, anonymous PICS, an open session, then the stored target).
- Flagged assumption (spec-less edge probe): the STM-03 edge-coverage row stays unclassified and unresolved; this plan claims no edge beyond the narrowers' fail-closed answers.

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path or file access: the callers moved onto channels 95-01 and 95-10 already registered.

## Verification

- Task 1 verify: jest over the six listed suites plus the update-follow-ups and remove-copies suites (165 tests), `pnpm codecheck`, prettier over the written paths, all green.
- Task 2 verify: both deleted modules absent, jest over the five listed suites (133 tests), `pnpm codecheck`, `pnpm backend-di-ceilings` (PASS jestMock=1173), prettier, all green.
- Task 3 verify: `steamBridgeInstallPortComplete.test.ts` 25 tests, prettier, green.
- Full `pnpm exec jest src/backend meta`: 16,739 passed, 1 failed (`steamBridgeWalk.oracle.test.ts`, the log-prefix golden, deviation 4); after d3ac21705 that suite, the originals oracle and the gate pass (103 tests). `steamAuthSessionPolicy.test.ts` (deviation 2) passes (16). `pnpm codecheck` and `pnpm backend-di-ceilings` were clean at the Task 2 commit; the follow-up touched only a test file.

## Self-Check: PASSED

- FOUND: src/backend/storeManagers/steam/bridge/launchTarget.ts, shimDrmWrapper.ts, session/bridgeShims.ts, session/bridgeReplies.ts
- DELETED (verified): shimGenerate.ts, shimPlacement.ts, bridge/__tests__/shimGenerate.test.ts, both oracle runners
- FOUND commits: 2866edda7, 0a3e7c45a, 22854438e, d3ac21705
