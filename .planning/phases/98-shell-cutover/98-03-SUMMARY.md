---
phase: 98-shell-cutover
plan: 03
subsystem: testing
tags: [schedule-tests, row-census, sub-phase-split, steam, gog, legendary, nile, sideload]

requires:
  - phase: 98-shell-cutover
    provides: plan 98-02's dating rule and its judgment calls (the largest sub-phase among the functions that reach a row)
provides:
  - every schedule row dated 98 in the sideload, Legendary, Nile, GOG, Steam services, Steam launch and Steam library schedules and in steamLibPortComplete names the sub-phase (98, 98.1 to 98.5) that deletes its last caller
  - legendaryShimSchedule.ALLOWED_DELETED_BY and nileShimSchedule.ALLOWED_DELETED_BY admit the ROADMAP-declared 98.N
  - the list of rows left at 98, each with the 98 plan that deletes it (for 98-10, 98-11, 98-12)
affects: [98-01, 98-06, 98-10, 98-11, 98-12, 98-13, 98.1, 98.2, 98.3, 98.4, 98.5]

actuals:
  tokens: 32800
  tasks: 3
  commits: 3
plan_head_before: 6db7947c331d0ad6ba03a40e4fa44d2dcf835a52
plan_head_after: badbef365b6bf93c5a0453de68cd9ac7053b7d05

tech-stack:
  added: []
  patterns:
    - "A row's deletedBy is the largest sub-phase among the functions that reach it, applied through the router member (stop and repair are 98.3, uninstall/install/update with a bridge arm 98.3, getSettings and getGameInfo 98.4 because protocol.ts and the quit handler read them)"
    - "An allowed list takes only the 98.N the ROADMAP declares: withDeclaredSubphases([98], roadmapText()) spread into the literal, so 91.2 and 93.N stay refused"

key-files:
  created: []
  modified:
    - src/backend/__tests__/sideloadShimSchedule.test.ts
    - src/backend/__tests__/legendaryShimSchedule.test.ts
    - src/backend/__tests__/nileShimSchedule.test.ts
    - src/backend/__tests__/gogShimSchedule.test.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/steamLaunchShimSchedule.test.ts
    - src/backend/__tests__/steamLibShimSchedule.test.ts
    - src/backend/__tests__/steamLibPortComplete.test.ts

key-decisions:
  - "Router Game classes are 98.4 (protocol.ts and the quit handler's gameTitle read getGame().getGameInfo() and getSettings()); the Legendary and GOG library routers are 98.5 (their mirror oneWayFrames read getGameInfo through them); the Nile and sideload library routers and the sideload view are 98.4"
  - "Mirrors, the boot pulls that feed them and the frame listeners are 98.5; stop, repair, the macArch install-info read and the bridge/bottle/lease family are 98.3"
  - "steambridgeDialogDisplayed stays 98 for 98-06; the other rows left at 98 are the game-details channels of 98-10 to 98-12"

requirements-completed: [RET-01]

coverage:
  - id: D1
    description: "No schedule row in the eight files is dated 98 unless a named 98 plan deletes it; all eight tests and the 97 row census are green with 98.1 to 98.5 legal"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "npx jest src/backend meta (586 suites passed, 14781 tests passed, 0 failed) and the three task verify commands"
        status: pass
    human_judgment: false
  - id: D2
    description: "Judgment calls on shared and generic rows (the router classes, the session shim, getBottleGameSettings) are the operator's to confirm"
    requirement: RET-01
    verification: []
    human_judgment: true
    rationale: "Dating a row is a reading of the importer graph; a wrong date is caught by the sub-phase's own importer pass, not by a test"

rows_left_at_98:
  - {row: legendaryChangeInstallPath, file: legendaryShimSchedule, plan: 98-12}
  - {row: legendaryLaunchOptions, file: legendaryShimSchedule, plan: 98-11}
  - {row: legendaryExtraInfo, file: legendaryShimSchedule, plan: 98-11}
  - {row: legendaryGameInfo, file: legendaryShimSchedule, plan: 98-10}
  - {row: nileChangeInstallPath, file: nileShimSchedule, plan: 98-12}
  - {row: nileChangeVersionPinnedStatus, file: nileShimSchedule, plan: 98-12}
  - {row: gogExtraInfo, file: gogShimSchedule, plan: 98-11}
  - {row: gogLaunchOptions, file: gogShimSchedule, plan: 98-11}
  - {row: gogChangePinnedStatus, file: gogShimSchedule, plan: 98-12}
  - {row: steambridgeDialogDisplayed, file: steamServicesShimSchedule, plan: 98-06}
  - {row: steamExtraInfo, file: steamLaunchShimSchedule, plan: 98-11}
fixtures_that_must_stay_98: []
---

# Phase 98 Plan 03: Re-date the Steam, GOG, Legendary, Nile and sideload schedule rows Summary

**All 152 rows that said "deleted by 98" in eight schedule tests now name the sub-phase (98 to 98.5) that deletes their last caller; 11 stay 98 for the plans that port their channel, and the Legendary and Nile allowed lists accept the declared 98.N.**

## What was done

- **Task 1 (tracer), `2e9dd030dc`:** the sideload schedule. `sideloadUninstall` 98.2, `sideloadStop` 98.3, the router pair and the view 98.4. Green end to end before expansion.
- **Task 2, `f8bfa349b0`:** GOG, Legendary, Nile. `legendaryShimSchedule.ALLOWED_DELETED_BY` and `nileShimSchedule.ALLOWED_DELETED_BY` spread `withDeclaredSubphases([98], roadmapText())` into their lists, with a positive check for 98.1 to 98.5 in both self-tests. GOG already admitted them. The `routerShim` and `libraryShim` factories take the date as an argument.
- **Task 3, `badbef365b`:** the three Steam schedules and `steamLibPortComplete`.

## Rows moved, per file

| File | 98 | 98.1 | 98.2 | 98.3 | 98.4 | 98.5 | Rows |
| --- | --- | --- | --- | --- | --- | --- | --- |
| sideloadShimSchedule | 0 | 0 | 1 | 1 | 3 | 0 | 5 |
| legendaryShimSchedule | 4 | 0 | 9 | 2 | 2 | 1 | 18 |
| nileShimSchedule | 2 | 0 | 6 | 4 | 4 | 4 | 20 |
| gogShimSchedule | 3 | 6 | 9 | 4 | 2 | 5 | 29 |
| steamServicesShimSchedule | 1 | 0 | 8 | 38 | 16 | 0 | 63 |
| steamLaunchShimSchedule | 1 | 0 | 8 | 23 | 7 | 0 | 39 |
| steamLibShimSchedule | 0 | 0 | 0 | 7 | 0 | 1 | 8 |
| steamLibPortComplete (poll control) | 0 | 0 | 0 | 1 | 0 | 0 | 1 |

The row totals are larger than the plan's 152 because the plan's counter saw only `deletedBy: 98` properties; rows built through `routerShim(..., 98)`, `libraryShim(...)` and the `.map` tables, plus the seven `ROUTER_BRANCHES` copies in steamLaunch (each carries its schedule row's date), are counted here. The plan's own counter now prints `rows-dated-98 2` for the four Steam files (bound 15) and 0 for the sideload file.

## Rows left at 98 (each deleted by a named 98 plan)

| Row | File | Deleting plan |
| --- | --- | --- |
| `legendaryGameInfo` | legendaryShimSchedule | 98-10 (no non-test caller at HEAD; the router reads the mirror) |
| `legendaryExtraInfo`, `gogExtraInfo` | legendary, gog | 98-11 (getExtraInfo) |
| `legendaryLaunchOptions`, `gogLaunchOptions` | legendary, gog | 98-11 (getLaunchOptions) |
| `steamExtraInfo` | steamLaunchShimSchedule | 98-11 (getExtraInfo) |
| `legendaryChangeInstallPath`, `nileChangeInstallPath` | legendary, nile | 98-12 (changeInstallPath) |
| `nileChangeVersionPinnedStatus`, `gogChangePinnedStatus` | nile, gog | 98-12 (changeGameVersionPinnedStatus) |
| `steambridgeDialogDisplayed` | steamServicesShimSchedule | 98-06 (dialogDisplayed answers a head: ack in process) |

No self-test fixture has to stay 98: the `shimRow`, listener and relocated fixtures in legendary, nile, gog and sideload are re-dated to 98.4, and the "98 is allowed" checks build their rows from a list of values, so 98-13's census allowance needs nothing from these files.

## Per-sub-phase work this hands the later planners

- **98.1:** the GOG rows `gogExecutable`, `gogProductApi` (shortcut resolvers), `gogCheckOfflineInstaller` (the `callTool` resolver), `gogAchievements`, `gogPlaytimeGet` (runner misc) and `gogPresenceSettingChanged` (a settings-write side effect).
- **98.2:** Epic, GOG, Nile and sideload `uninstall`, `forceUninstall`, `import`, `moveInstall`, `refresh`, `listUpdates`, `syncSaves`; `legendaryClearCache`, `legendaryCleanup`, `gogClearCache`, `gogAchievementsClear` (the cache and reset family); the Steam refresh, update-check, Play-here and direct-launch-verdict rows (`steamsvcRefresh`, `refreshThroughRust`, `noteRefreshTrigger`, `steaminstallDetectUpdates`, `parseUpdateStates`, `steambridgePlayHere`, `steamlaunchPlay`, `steamlaunchLaunchWithoutSteamOnce`, `steamlaunchDirectLaunchVerdict`, `toView`, `isNativeFromMirror`, `isSteamGameAvailable`).
- **98.3:** `repair` and `stop` for every runner (`legendaryRepair`, `gogRepair`, `nileRepair`, `nileStop`, `nileStopGame`, `sideloadStop`, `bestEffortTrackedKill`), the install-info rows that `macArch/recovery.ts` also reaches (`legendaryGetInstallInfo`, `gogInstallInfo`, `nileInstallInfo`), `registerGogMacArchVerdictListener`, `registerSteamMacArchVerdictListener`, and the whole Steam bridge, bottle, install flight, download hand-off and lease family in the three Steam schedules.
- **98.4:** the router Game classes (`GogRouterGame`, `LegendaryRouterGame`, `NileRouterGame`, `SideloadRouterGame`, `SteamRouterGame`), `NileRouterLibrary`, `SideloadRouterLibrary`, `sideloadedStoreView`, `gogRefreshInstalled`, `legendaryRefreshInstalled`, `nileRefreshInstalled`, `nileInstallState`, the Steam boot-`init` auth trigger family, the quit-handler reads (`steambridgeHelperHosting`, `parseHelperHostingReply`), the Steam session shim object and its types, `findSteamGameInfo`, `isBottleEligibleFromMirror`, `getBottleGameSettings`, `SteamGameHandle`, `steamlaunchEnrich`.
- **98.5:** `GogRouterLibrary`, `LegendaryRouterLibrary`, the Nile mirror, its pull and listener, the GOG mirror, pull and listener, `gogLibrarySnapshot`, `nileLibrarySnapshot`, `SteamLibraryMirror`.

Rows still dated 99 or 101 are untouched (`deletedBy: 101` rows stay with 98.3's own work, RESEARCH Pitfall 4).

## Deviations from Plan

**1. [Rule 1 - Bug] steamLaunch's own type forbade the new dates**
- **Found during:** Task 3
- **Issue:** `RouterBranch.deletedBy` was the union `95.1 | ... | 98`, which a 98.3 branch row cannot satisfy.
- **Fix:** the union gains 98.1 to 98.5. Also made `routerShim` date arguments explicit in GOG and Nile (no silent default of 98), kept the sideload factory's default but moved it to 98.3 so its self-tests still build a legal row.
- **Files modified:** `src/backend/__tests__/steamLaunchShimSchedule.test.ts`, the four router-factory schedules.
- **Commits:** `badbef365b`, `f8bfa349b0`

**2. [Rule 1 - Bug] Sideload was dated once, then re-dated inside Task 2's evidence**
- **Found during:** Task 2, importer pass for the router classes
- **Issue:** the tracer dated the sideload router pair 98.3 (reasoned from `stop`). The importer pass for Task 2 found `protocol.ts` and the quit handler's `gameTitle` reading `getGame().getGameInfo()`, which makes the Game class 98.4 for every runner.
- **Fix:** amended the Task 1 commit before any later commit relied on it (`2e9dd030dc`).

**Total deviations:** 2 auto-fixed (Rule 1). **Impact:** none on scope.

## Judgment calls worth a second look

- **The Steam session shim object is 98.4, not the 98.3 the family table gives the lease client.** `releaseForShutdown` is called by a quit-handler dep in `sidecar/bootstrap.ts` (98.4), so `createSteamSessionShim`, `SteamSessionShim`, `createRustCmClient`, `invokeSteamCm` and the five session and CM types wait for it. `acquireAuthenticated`, `steamsvcSessionAcquire` and `dropLeases` stay 98.3 (their callers are the drivers and the lease-drop listener).
- **`steamlibMacArch` is 98.3.** `library/macArch.ts` is called by `installReconcile.ts` (a row at 101) as well as the 32-bit reinstall prompts; 97.3-16 judged the router the last caller and I kept that, dating it with the 98.3 prompts. If 98.3 finds `installReconcile.ts` still calls `verifyMacArchGroundTruth`, re-date to 101 and say why.
- **`getBottleGameSettings`, `isBottleEligibleFromMirror`, `SteamGameHandle` are 98.4**, because the router's `getSettings` is last called from `protocol.ts` (line 207, a deep link). If 98.4 ports that read first, these go with it.
- **`gogPresenceSettingChanged` is 98.1.** The listener fires from the TS settings write; RESEARCH line 408 ports it as a side effect of the Rust settings writer.
- **`legendaryGetInstallInfo`, `gogInstallInfo`, `nileInstallInfo` are 98.3, later than 98-11.** `macArch/recovery.ts` also calls `getInstallInfo` for every runner. 98-11 can port the channel but cannot delete these rows; 98.3 does.
- **`nileInstallState`, `nileRefreshInstalled`, `legendaryGameInfo` have no caller outside their router.** I dated them with the router (98.4) except `legendaryGameInfo`, kept at 98 for 98-10 because its channel is a getGameInfo op.
- **`getLastKnownSteamUpdateState` is 98.3**, via `autoUpdateAttempts.ts` (called by `bridgeMaintenanceDriver.ts` and `downloadHandOff.ts`).

## Known Stubs

None.

## Self-Check: PASSED

- Commits `2e9dd030dc`, `f8bfa349b0`, `badbef365b` exist on `phase/98-shell-cutover`.
- All eight schedule and port-complete tests green; `npx jest src/backend meta`: 586 suites passed, 0 failed (14781 tests passed).
- `npx tsc --noEmit -p .` reports nothing in the eight files; `npx prettier --check` is clean on all eight.
