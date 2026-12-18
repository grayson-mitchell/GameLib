---
phase: 98-shell-cutover
plan: 02
subsystem: testing
tags: [schedule-tests, row-census, ownership-doc, todo-rehoming, sub-phase-split]

requires:
  - phase: 97.3-steam-bridge-cutover-ts-deletion-and-live-gate
    provides: the row census and the 97 row floor this plan keeps green (own-line rows kept, none deleted)
provides:
  - every schedule row that was dated 98 names the sub-phase (98, 98.1 to 98.5) that deletes its last caller
  - engineWinePortComplete's range test closed at 98.5
  - the D-12 todo that holds check 4 of the Phase 93 live checks for Phase 99
affects: [98-13 row census, 98.1, 98.2, 98.3, 98.4, 98.5, 99]

actuals:
  tokens: 26000
  tasks: 3
  commits: 3
plan_head_before: aba1b81e2081e1e6cdc158d3c58e18ee9ce3ed5c
plan_head_after: 10afe918e9cc38752d0dcff9c8a8d4338844153e

tech-stack:
  added: []
  patterns:
    - "A row's deletedBy is the largest sub-phase among the functions that reach it; a bootstrap.ts wiring line follows the feature it feeds, and a row whose only caller is generic boot wiring or a mirror goes to 98.5"

key-files:
  created:
    - .planning/todos/pending/2026-12-17-phase-99-finished-list-survives-an-upgrade.md
  modified:
    - src/backend/__tests__/infoShimSchedule.test.ts
    - src/backend/__tests__/engineWineShimSchedule.test.ts
    - src/backend/__tests__/humbleShortcutsShimSchedule.test.ts
    - src/backend/__tests__/launchPortComplete.test.ts
    - src/backend/__tests__/storeMirrorSchedule.test.ts
    - src/backend/__tests__/engineWinePortComplete.test.ts
    - .planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-STATE-OWNERSHIP.md
    - .planning/todos/pending/2026-12-17-phase-93-download-queue-live-checks.md

key-decisions:
  - "Rows are dated by the function that reaches them, not by the file: the Epic and GOG router stop() (run by the kill channel) is 98.3, so getLaunchSettings, engineKeyFor, killBottleWineServerWith and trackedKill are 98.3"
  - "Bootstrap wiring follows the feature it feeds (quit deps 98.4, createSteamBottle 98.3); the abort registry, window raiser and the macArchKnownFix mirror frames are generic wiring or mirrors, 98.5"
  - "engineWinePortComplete's upper bound is 98.5, closed, not removed"

requirements-completed: [RET-01]

coverage:
  - id: D1
    description: "No schedule row in the five files is dated 98 unless a named 98 plan deletes it; the five schedule tests are green with 98.1 to 98.5 legal"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "npx jest src/backend/__tests__/infoShimSchedule.test.ts engineWineShimSchedule humbleShortcutsShimSchedule launchPortComplete storeMirrorSchedule engineWinePortComplete (full src/backend/__tests__ + meta run: 8062 passed, 0 failed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Check 4 (finished list survives an upgrade) re-homed to a Phase 99 todo, the 93 todo points at it (D-12)"
    requirement: RET-01
    verification:
      - kind: other
        ref: "pnpm planning-gates (13/13 passed)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Each re-dated row names the right deleting sub-phase (a judgment call per row; later 98.x planners re-check with their own importer pass)"
    verification: []
    human_judgment: true
    rationale: "The dates rest on caller analysis by function; no test can say that a row's last caller really leaves in the named sub-phase."

duration: ~55min
completed: 2026-12-18
status: complete
---

# Phase 98 Plan 02: Re-date the 98 schedule rows Summary

**100 schedule rows that said "deleted by 98" now name the 98 sub-phase that deletes their last caller (98.1 to 98.5), and check 4 of the Phase 93 live checks is re-homed to a Phase 99 todo.**

## What was done

- **Task 1 (tracer), `2c996fd5b6`:** `getCrossoverIndex` is 98.1 (caller `enrichmentFlowRegistration.ts`, compatibility marks), `clearWikiGameInfoCache` is 98.2 (caller `utils.ts` `clearCache`). Header prose names the split. Schedule test green.
- **Task 2, `3fb39ca694`:** the four other schedule files plus `engineWinePortComplete.test.ts`, with the ownership doc the storeMirror test reads.
- **Task 3, `10afe918e9`:** the Phase 99 todo and the pointer in the 93 todo.

## Rows moved, per file

| File | 98 | 98.1 | 98.2 | 98.3 | 98.4 | 98.5 | Total |
| --- | --- | --- | --- | --- | --- | --- | --- |
| infoShimSchedule | 0 | 1 | 1 | 0 | 0 | 0 | 2 |
| engineWineShimSchedule | 2 | 13 | 7 | 28 | 7 | 3 | 60 |
| humbleShortcutsShimSchedule | 1 | 7 | 4 | 0 | 6 | 0 | 18 |
| launchPortComplete | 0 | 0 | 2 | 5 | 2 | 1 | 10 |
| storeMirrorSchedule | 0 | 0 | 2 | 2 | 3 | 3 | 10 |
| **Total** | **3** | **21** | **16** | **35** | **18** | **7** | **100** |

Fifteen self-test fixtures (engineWine 5, humbleShortcuts 6, storeMirror 4) carried a 98 literal that no self-test asserts on; they are re-dated to a legal sub-phase (98.1 in the first two, 98.4 in storeMirror, kept consistent with what the doc-parser fixture asserts). No fixture has to stay 98, so 98-13's per-file census allowance needs none from these files.

## Rows left at 98 (each deleted by a named 98 plan)

| Row | File | Deleting plan |
| --- | --- | --- |
| `setEngineOnline` | engineWineShimSchedule | 98-09 (online-monitor state machine) |
| `engineDialogDisplayed` | engineWineShimSchedule | 98-06 (dialogDisplayed handler) |
| `registerDevEpicCookieSweepFlow` | humbleShortcutsShimSchedule | 98-05 (dead dev cookie-sweep channel) |

The verify counter prints `rows-dated-98 3` (bound 5).

## Per-sub-phase work this hands the later planners

- **98.1:** `discoverAlternativeWine`, `getDefaultWineBinary`, `resolveEngineToolSettings`, the ten engineWine resolvers (`toggleDXVK` family, `getEngineState`, `winetricks*`, `runWineCommand*`, `callTool`), the six `resolve*` shortcut resolvers and `registerShortcutsResolvers`, `getCrossoverIndex`.
- **98.2:** `removeGameBottle`, `isWritableEngineOverride`, `importEngineSettings`, `isEpicServiceOffline`, `runnerCall`, `answerFunnelHook`, `hookRefusal` (and the glue `settleExecResult`), `addShortcuts`, `removeShortcuts`, `removeNonSteamGame`, `recomputeHumbleOwnership`, `clearWikiGameInfoCache`, the `nile_library` and `nile_install_info` mirrors.
- **98.3:** the Steam bridge and bottle rows (the engineWine twins and shims behind `bridgeInstallDriver.ts`, `bridgeWineTools.ts` and `steam/engine/*`), the router `stop()` family (`getLaunchSettings`, `engineKeyFor`, `killBottleWineServerWith`, `trackedKill`, `launchSettingsFor`), the runner transport behind `shutdownWine` (`wineCommandRun`, `spawnAsyncRun`, `runnerKill`, `createRunnerAdapter`, `settleWineCommandResult`, `createRunnerStreams`, `createSpawnAsync`), the `macArchStore` and `steam_metadata` mirrors.
- **98.4:** the login-window seam family (5 rows), `registerProcessShortcut`, `wineReleasesInfoReady`, the quit-handler reads (`trackedKillAll`, `gamesRunning`, `gamesList`), `launchRun`, `createLauncher`, `settleLaunchStatus`, `announceReadoptedGames`, `configStore` and the two settings documents.
- **98.5:** `runnerAbort`, `createRustWindowRaiser`, `readKnownFixes`, and the `sideloadedStore`, `steam_known_fix_reports` and `steam_direct_launch_verdict` mirrors.

Notes the later planners need: the `registerEngineWineResolvers` wiring on the `toggleDXVK` row must follow the file's last row (`wineReleasesInfoReady`, 98.4) when 98.1 deletes the rest; the `registerLaunchManagerHooks` wiring on the `trackedKill` row (98.3) serves the hook arm that 98.2 retires, so 98.2 moves it.

## Deviations from Plan

**1. [Rule 3 - Blocker] The ownership doc moved with the storeMirror schedule**
- **Found during:** Task 2
- **Issue:** `storeMirrorSchedule.test.ts` asserts its `SCHEDULE` equals the "TS mirror deleted" column of `.planning/phases/82-.../82-STATE-OWNERSHIP.md` and that the two settings documents' notes read `TS mirror deleted: <due> (R3`. Re-dating the schedule alone fails both. The file is not in the plan's `files_modified`.
- **Fix:** moved the eight store cells and the two notes in the doc and appended a dated amendment table (the same shape the 92.2-01 and 92.3-20 amendments use).
- **Files modified:** `.planning/phases/82-guardrails-hygiene-and-shared-safety-primitives/82-STATE-OWNERSHIP.md`
- **Commit:** `3fb39ca694`

**2. [Rule 3 - Blocker] Other 98 pins in the files this plan owns**
- **Found during:** Task 2
- **Issue:** `storeMirrorSchedule.test.ts` pinned `nile_library`, `nile_install_info`, `sideloadedStore` and `macArchStore` to 98 in two tests (`toEqual([store, 98])`, `toBe(98)`), which the row counter does not see; `launchPortComplete.test.ts` held `RUNNER_INTERIM_GLUE_DELETED_BY` as the literal list `[97, 98]`.
- **Fix:** the two storeMirror tests now pin each store's new value; the glue allow-list is built with `withDeclaredSubphases([97, 98], roadmapText())` (a `ReadonlySet`, `.has`), as the plan directed for literal lists.
- **Commit:** `3fb39ca694`

**Total deviations:** 2 auto-fixed (both Rule 3). **Impact:** none on scope; both are what "re-date a row" needs to keep the suites green.

One transient: an early full run of `src/backend/__tests__` plus `meta` showed 7 failed tests in 1 suite while I was creating the todo file; the identical re-run passed (8062 passed, 0 failed, 29 skipped). I did not identify the failing suite from the first run; a test reading `.planning/todos` mid-write is the likely cause, not confirmed.

## Judgment calls worth a second look

- `wineReleasesInfoReady` is 98.4, not 98.1: its listener is fed by `utils/releases.ts` (98.4); dropping the listener at 98.1 would silently drop the wine list refresh.
- `runnerCall` and `settleExecResult` are 98.2 because `callRunner` has no non-test caller, while the adapter's wine command member keeps the file alive to 98.3. If 98.2's importer pass finds a `callRunner` user, re-date both.
- `configStore` and the two settings documents are 98.4 (sign-in frames, `protocol.ts`, releases, themes and the boot read them), later than the table's "settings are 98.1".
- `engineWinePortComplete`'s upper bound became `r.deletedBy > 98.5`: the latest phase any re-dated engineWine row names, closed.

## Known Stubs

None.

## Self-Check: PASSED

- Created todo exists: `.planning/todos/pending/2026-12-17-phase-99-finished-list-survives-an-upgrade.md` FOUND.
- Commits `2c996fd5b6`, `3fb39ca694`, `10afe918e9` are ancestors of HEAD.
- Acceptance: `deletedBy: 98` count in `infoShimSchedule` 0; verify counter `rows-dated-98 3` (<= 5); `grep -c "r.deletedBy > 98)"` in `engineWinePortComplete` 0; the 93 todo cites D-12 and the new todo; `pnpm planning-gates` 13/13.
- Prettier clean on all five test files plus `infoShimSchedule`.
