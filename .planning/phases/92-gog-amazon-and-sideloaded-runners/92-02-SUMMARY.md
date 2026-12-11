---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 02
subsystem: testing
tags: [schedule-tests, deletedBy, roadmap-subphases, 82-state-ownership, jest]

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-01 (the 92 / 92.1 / 92.2 split declared in the ROADMAP)"
provides:
  - "src/backend/testUtils/roadmapPhases.ts: roadmapText and withDeclaredSubphases, one reader of roadmap-declared sub-phases"
  - "every Phase 92 survivor row, mirror cell and ownership cell names 92.1 or 92.2; no `deletedBy: 92` literal is left under src/ or meta/"
  - "82-STATE-OWNERSHIP.md amended 2026-12-11 (16 cells, gog-runtime, nile-runtime, sign-in-probe-state, umu)"
affects: [92.1 delete lists, 92.2 delete lists, 92-25 handoff]

actuals:
  tokens: 95000
  tasks: 3
  commits: 2

tech-stack:
  added: []
  patterns:
    - "withDeclaredSubphases(base, roadmap): a base list plus only the roadmap-declared N.M of an integer in base"

key-files:
  created:
    - src/backend/testUtils/roadmapPhases.ts
  modified:
    - src/backend/__tests__/humbleShortcutsShimSchedule.test.ts
    - src/backend/__tests__/infoShimSchedule.test.ts
    - src/backend/__tests__/launchPortComplete.test.ts
    - src/backend/__tests__/engineWineShimSchedule.test.ts
    - src/backend/__tests__/storeMirrorSchedule.test.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - .planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-STATE-OWNERSHIP.md

key-decisions:
  - "The measured census wins over the outline: setupWineEnvVars and winePathGet go to 92.1 (GOG-only callers), not 92.2"
  - "launcher.ts and runnerAdapter.ts are binders, not callers: a row is judged by who calls the member, not who binds it"
  - "A flag is kept only for a surviving caller that is real code; comment-only and namesake hits are dropped"
  - "macArchStore goes to 92.1: offerWindowsReinstall never touches the store"

patterns-established:
  - "Row-comment flag format: `92-02 flag F-x: <file> (<phase>)`, with the owed decision named for the 92.2 planner"

requirements-completed: [STO-02]

duration: 95min
completed: 2026-12-11
status: complete
commits: 2
plan_head_before: e52e5ffe5c07a8dfb08fa20ac88f02486b725026
plan_head_after: bf6b278f537f0dd4b1384290693e725071517880
---

# Phase 92 Plan 02: Retarget the 92 survivors to 92.1 and 92.2 Summary

**Every Phase 92 survivor now names the sub-phase that really deletes it: three schedule tests read ROADMAP-declared sub-phases, 54 rows, 16 mirror cells and the 82 ownership table moved to 92.1 or 92.2, and each flagged row records its surviving outside callers.**

## Accomplishments

- Tracer (`5f0bb238a6`): `roadmapPhases.ts` plus wiring in humbleShortcuts, info and launchPortComplete (three lists). Each file has a self-test: 92.1 and 92.2 accepted, an undeclared 92.5 rejected, and the real `roadmapText()` read confirmed.
- Retarget (`bf6b278f53`): 54 live rows and 3 planted fixtures, the planted-glue default, 16 `storeMirrorSchedule` cells (the two `.toBe(92)` assertions became `.toBe(92.2)`), the 82 table, `registerSteamSignInChangedListener` (94 -> 92.2), and the source prose in 23 files.
- `grep -E 'deletedBy: 92([^.0-9]|$)'` over `src` and `meta` is 0 (was 56). The `PAT` prose count is 3 (was 24 after the 56 literals): all three are history phrased "moved 92 -> 92.x".
- Verified: 49 suites, 2830 tests green across the Schedule, PortComplete, Census, Ledger and Gates patterns; `pnpm codecheck` clean; prettier clean on every `.ts` path (the 82 doc is prettier-ignored).

## Census versus the outline

The census grepped each name over non-test `src/` with comment lines dropped, then read each hit.

| Row | Outline | Measured | Reason |
|---|---|---|---|
| `setupWineEnvVars` | 92.2 F-S | **92.1** | Only caller is `save_sync.ts`, the GOG arm (`launcher.ts` only binds it). The `steam/bottle.ts` and `bridgeKnownFixes.ts` hits are comments |
| `winePathGet` | 92.2 F-L | **92.1** | Reached through `commandRunner.getWinePath`, called by `gog/games.ts` (2), `gog/setup.ts` (2) and `save_sync.ts`; the legendary router never calls it |
| `registerSteamSignInChangedListener` (steamServices) | 94 | 92.2 | Addition to the outline: the plan moves the `*` of sign-in-probe-state to the 92 column, and this row's `why` cites the flip |

All other targets match (b). Flags the census **dropped** (the hit is a comment, a namesake or another export of the same file, not a caller):

- `runnerCall` F-L: its callers are `gog/library.ts`, `nile/library.ts` and `storeManagerCommon/games.ts`.
- `setupEnvVars`, `getKnownFixesEnvVariables`, `verifyWinePrefix`, `prepareLaunch`, `settle*` glue F-S: the Steam hits are comments. The three `storeManagers/index.ts` `prepareLaunch` hits are the `StoreLaunchHooks` member, a namesake.
- `askForceUninstall` F-S: the `protocol.ts` and `steamFlowRegistration.ts` hits are comments, `gameTitle.ts` only mentions it.
- `removeRecentGame` F-S: `bridgeLaunchRoute.ts` imports only `addRecentGame` from that file.
- `getUmuId` F-U: the only code caller is `storeManagerCommon/umuGameId.ts`.

`macArchStore` finding: `offerWindowsReinstall` (recovery.ts 157-253, the only thing `legendary/mirror/oneWayFrames.ts` calls) never reads or writes the store. Its readers are `checkInstalledMacArch` (`gog/games.ts`), `recordedMacArch` and `scheduleMacArchSweep` (`gog/library.ts`), so the cell is 92.1.

## Flagged rows

| Row | Flag | Surviving caller | That caller's phase |
|---|---|---|---|
| `getLaunchSettings` (engineWine) | F-L | `storeManagers/legendary/router/legendaryRouterGame.ts` via `launchSettingsFor` | 98 (`LegendaryRouterGame`) |
| `engineKeyFor` | F-L | `legendaryRouterGame.ts` | 98 |
| `engineKeyFor` | F-S | `storeManagers/steam/engine/engineSync.ts` | 96 (the bottle lifecycle rows that list it) |
| `engineKeyFor` | other | `sidecar/engineWineResolvers.ts` | 98 (settings validation, per its row comment) |
| `trackedKill` | F-L | `legendaryRouterGame.ts` | 98 |
| `createRustLoginWindowSeam`, `registerLoginWindowSeam`, `createLoginWindowSeamSlot`, `classifyCookieRead` | F-D | `sidecar/oauthLoginCapture.ts`, `oauthLoginFlowRegistration.ts`, `runnerAuthFlowRegistration.ts` | no schedule row of their own |
| (same four) | F-D | `sidecar/devEpicCookieSweepRegistration.ts` | 98 (`registerDevEpicCookieSweepFlow`) |
| `addShortcuts`, `removeShortcuts` | F-L, F-S | `legendaryRouterGame.ts`, `steam/router/steamRouter.ts` | 98, 98 (`SteamRouterGame`) |
| `removeNonSteamGame` | F-L | `legendaryRouterGame.ts` | 98 |
| `recomputeHumbleOwnership` | F-S | `sidecar/steamFlowRegistration.ts` (`handleRefreshLibrary`) | 98 |
| launchPortComplete glue `launchEngineStep.ts` `[runLaunchEngineStep, launchSettingsFor]` | F-L | `legendaryRouterGame.ts` (`launchSettingsFor`) | 98 |

One more item for the 92.2 and 92.1 planners: `askForceUninstall` (92.1) carries `wiring: ['registerLaunchManagerHooks']`, but that hooks registration lives until 92.2 (D-16). When 92.1 deletes the row, the wiring ownership must move to a 92.2 hooks row.

## Prose kept at 92 (PAT lines)

- `storeMirrorSchedule.test.ts:61`: the new amendment header says "none is deleted in 92 itself".
- `infoShimSchedule.test.ts:218`: "so phase 92.2 deletes it (moved 92 -> 92.2; ...)", history.
- `humbleShortcutsShimSchedule.test.ts:169`: "deletedBy 92 (moved 92 -> 92.2 by 92-02)", history.

Dated history paragraphs, lines that only say GOG's Rust side is 92, and the 530 `gogConfigStore: 92` planted fixture in `storeMirrorSchedule` were left alone by design.

## Deviations from Plan

**1. [Rule 1 - Bug] Humble test used 90.3 as an "undeclared decimal"**
- **Found during:** Task 1 verify
- **Issue:** With the roadmap-reading set, 90.3 (and 91.1, 91.2) are declared sub-phases of a listed integer, so the old negative case 90.3 turned legal.
- **Fix:** The negative cases use 90.9 and 93.5, and the test is named for "a decimal the roadmap does not declare".
- **Files modified:** `humbleShortcutsShimSchedule.test.ts`
- **Commit:** `5f0bb238a6`

**2. [Rule 1 - Bug] A BSD `sed -i` call left a stray `launchPortComplete.test.ts-E`**
- Found and deleted before any staging; never committed.

Scope note: humbleShortcuts now also accepts 90.3, 90.4, 91.1 and 91.2 as `deletedBy` values, which follows from "every declared sub-phase of a listed integer" in the plan's design.

## Owed forward

- 92.1: deletes the rows and cells set to 92.1 together with their files.
- 92.2: deletes the 92.2 rows and resolves every F-L, F-S, F-D and F-U flag (remove the surviving caller in 92.2, or move the row to that caller's phase at 92.2 plan time).

## Known Stubs

None.

## Threat Flags

None (test and planning data only).

## Self-Check: PASSED

- `src/backend/testUtils/roadmapPhases.ts` exists; the 82 doc has `### 2026-12-11 (Phase 92 planning`.
- Commits `5f0bb238a6` (tracer, 4 paths) and `bf6b278f53` (retarget) are ancestors of HEAD; the tracer is the commit before the retarget.
