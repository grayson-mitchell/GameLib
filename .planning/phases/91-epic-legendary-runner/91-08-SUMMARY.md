---
phase: 91-epic-legendary-runner
plan: 08
subsystem: testing
tags: [legendary, epic, oracle, golden, library, seeds, third-party, install-info, update-detection, scripted-runner]

requires:
  - phase: 91-03
    provides: the redacted real transcripts (list, info-json, move) and the leak scan that also walks golden/ and its seeds
  - phase: 91-06
    provides: the oracle harness (withLegendaryOracleProfile, writeOrCompareGolden, syncManifest) and the scripted runner and rustInvoke
provides:
  - "src/backend/testUtils/legendaryOracle/libraryRig.ts: a real LegendaryLibraryManager over a seeded fake profile, recording calls, store writes, frontend messages, log lines and the in-memory library state"
  - "harness writeOrCheckSeed and syncSeeds: seeds are committed config trees that fail compare mode on a hand edit"
  - "golden/library: 93 cases and 46 seeds, MANIFEST { count: 93, floor: 93 }"
  - "golden/library_runner: 34 cases and 12 seeds, MANIFEST { count: 34, floor: 34 }"
affects: [91-12, 91-13]

actuals:
  tokens: 173900
  tasks: 3
  commits: 3
plan_head_before: 6ef704212bf76f748cced0f13baacfaee68ed101
plan_head_after: 8487e48b1b3c34055db7670559393fbcb7dde279

tech-stack:
  added: []
  patterns:
    - "a seed is a synthetic legendary config tree built by the test and checked byte for byte against the committed copy in compare mode, so the Rust replay copies the very same files"
    - "a rig records calls, store writes, frontend messages, log lines and the in-memory state per case; a throw is recorded as its text, and the engine's own JSON parse message is replaced by a placeholder"
    - "init() runs under jest fake timers so the Mac arch sweep it schedules never fires inside a case"

key-files:
  created:
    - src/backend/testUtils/legendaryOracle/libraryRig.ts
    - src/backend/storeManagers/legendary/__tests__/oracle/library.oracle.test.ts
    - src/backend/storeManagers/legendary/__tests__/oracle/libraryRunner.oracle.test.ts
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library/ (93 cases, MANIFEST.json, seed/)
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/library_runner/ (34 cases, MANIFEST.json, seed/)
  modified:
    - src/backend/testUtils/legendaryOracle/harness.ts
    - src/backend/testUtils/legendaryOracle/__tests__/harness.test.ts
    - src/backend/__tests__/oracle/oracleCommon.ts

key-decisions:
  - "Seeds are fully synthetic, including the title: no file of the operator's legendaryConfig and no capture-title metadata was copied (the capture title's real metadata is not in the committed transcripts, only its info output)"
  - "Staleness cases have short ids (library--staleness--*) because the slug of the first staleness title is 309 characters, past a file name's limit; assertCasesCoverTitles is handed the slugs of the titles a STALENESS_TITLES table covers, after the table is checked against the real titles and the real case ids"
  - "The library array written to the library store is recorded sorted by app name: its order follows readdir, which is not the behaviour under test"
  - "The retry case records what the TS does, four info runs (the initial one and three retries), not the three the plan's acceptance line names"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "golden/library: loadFile in every branch, getGameInfo, loadGamesInAccount, refreshInstalled, installState, getLaunchOptions, thirdParty add and remove, init and the staleness titles, recorded from the real manager over seeded config trees, 93 cases"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/legendary/__tests__/oracle/library.oracle.test.ts (99 tests, compare mode; MANIFEST count 93 == floor 93; every staleness title covered)"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/legendaryFixtureRedaction.test.ts (the leak scan walks golden/library/seed and golden/library_runner/seed)"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/library_runner: refresh, getInstallInfo, listUpdateableGames and changeGameInstallPath through the scripted runner over real transcripts, 34 cases"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/legendary/__tests__/oracle/libraryRunner.oracle.test.ts (38 tests, compare mode; MANIFEST count 34 == floor 34)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The seeds are shaped like legendary's files from reading the TS and the real captures, not from a real metadata, installed.json or assets.json of an account, so a field legendary writes that the TS never reads is absent from them"
    verification: []
    human_judgment: true
    rationale: "D-03 forbids copying the operator's library into a committed seed; the first live run of the Rust readers (91-12, 91-13) is where a real file meets them"

duration: 55min
completed: 2026-11-29
status: complete
---

# Phase 91 Plan 08: golden/library and golden/library_runner Summary

**The legendary library recorded from the real TypeScript before any Rust for it: the pure disk readers over 46 seeded config trees (93 cases) and the runner-backed reads through the scripted runner over the real transcripts (34 cases)**

## Performance

- **Duration:** about 55 min
- **Tasks:** 3 (the first a tracer)
- **Commits:** 3 task commits (plus this summary and the state commit)
- **Files:** 276 changed in the plan (3 test sources, 1 rig, 3 edited helpers, 129 goldens and manifests, seed files)

## Accomplishments

- `libraryRig.ts` builds a real `LegendaryLibraryManager` on `createTestManagerDeps` over a fresh fake-HOME profile, with real stores on a store root inside that profile (no case sees another's cache), the scripted runner and `requestRustInvoke` of 91-06, and a controllable online monitor. It records each call with its result or its thrown text, every `set` on the library and install stores, every frontend message, every `backend/logger` line (debug, info, warning, error) and the in-memory `libraryState` afterwards. No `jest.mock` is used.
- The harness gains `writeOrCheckSeed` and `syncSeeds`: a seed is committed under `golden/<slice>/seed/<seed>/`, write mode writes it, compare mode asserts the committed tree holds exactly those files with exactly those bytes, and a stale seed folder fails. Three harness tests cover them.
- golden/library, 93 cases: `loadFile` through `getGameInfo` for a normal installed Mac game, not installed, installed Windows, install size 0, Mac release and platform fallbacks, DLCs (base game platform, own platform, no base platform, a main game with no release info), UE namespace and the four UE categories, mods, mobile-only (Android, iOS, both), the mixed and the empty release info, missing `customAttributes`, `CanRunOffline`, the EA and Ubisoft flags, the provider fallback, `CloudSaveFolder` against `CloudSaveFolder_MAC`, `FolderName`, nine `keyImages` fallbacks, null and missing descriptions, the DLC item list, a recorded Mac arch verdict, and unusable metadata. Also `getGameInfo` (not in account, cached then `forceReload`, a reload of an unreadable or skipped file), `loadGamesInAccount`, `refreshInstalled` (valid, absent, corrupted, null, array, third-party appended with last wins, third-party only, corrupt, not an array, valid then corrupted), `installState`, `getLaunchOptions` (ten cases from a cached install info), `thirdParty` (add and remove, each with the file's bytes after the write), `init`, and the three staleness cases.
- golden/library_runner, 34 cases: `refresh` (not logged in, Epic offline, the real `list --third-party`, the expired-token, network-down and traceback answers, and a metadata file that makes `loadAll` throw), `getInstallInfo` (cached with a manifest, a cache without one, real Windows and Mac answers, a title with DLC, the `--offline` flag, the manifest-less retry, a retry that then succeeds, an unparsable answer, an error exit), `listUpdateableGames` (not logged in, app offline, Epic offline, error, abort mid-run, nothing, one, two across platforms, missing from assets, assets lacking the platform, each file unparsable, both missing) and `changeGameInstallPath` (in-memory updates with `move <app> <dir> --skip-move`, not loaded, not installed, runner error).
- Each runner case records the argv, the env with `LEGENDARY_CONFIG_PATH` as `<CONFIG>`, the abort id (`legendary-refresh`, `legendary-check-updates` or the app name), the log message prefix and whether an observer was given, in the shape the Rust replay also records, plus the `launch_epic_service_offline` asks. A path inside the profile is `<HOME>/...` in the golden.

## Task Commits

1. **Task 1: Tracer, one seeded Mac game through loadFile** - `9d6b2db02` (feat). Tracer gate: the verify command was re-run end to end in auto mode and passed, so expansion followed.
2. **Task 2: golden/library, 93 cases** - `1dd650c29` (feat)
3. **Task 3: golden/library_runner, 34 cases** - `8487e48b1` (feat)

**Plan metadata:** the docs commit that carries this file, STATE.md and ROADMAP.md.

## D-20 candidates

Kept as the TypeScript recorded them; the Rust plan that copies one files the todo (D-15). Case ids in brackets.

1. **`splice(-1, 1)` removes the last third-party entry for an absent app** (`library--thirdparty--remove-an-absent-app-drops-the-last-entry`): `findIndex` answers -1 and `splice(-1, 1)` drops the last element. Removing from an absent file writes `[]` and creates the file (`...remove-from-an-absent-file-writes-an-empty-list`), and removing from a corrupt file overwrites it with `[]` (`...remove-from-a-corrupt-file-empties-it`).
2. **A second add duplicates the entry**: there is no de-duplication (`...add-twice-duplicates-the-entry`). Adding to a corrupt file logs a warning and overwrites it with only the new entry, losing the rest (`...add-to-a-corrupt-file-overwrites-it`).
3. **An empty `releaseInfo` is skipped as mobile-only**, because `[].every(...)` is true (`library--loadfile--mobile-empty-release-info-skipped`). A release with no `platform` field is kept, with a warning (`...release-info-without-platform-warns`).
4. **`loadFile` throws instead of returning false** when `metadata`, `categories` or `releaseInfo` is missing, or a DLC's `mainGameItem` has no `releaseInfo` (`...metadata-key-missing-throws`, `...categories-missing-throws`, `...release-info-missing-throws`, `...dlc-main-game-without-release-info-throws`). Out of `getGameInfo` it reaches the caller; inside `refresh` it aborts the `loadAll` loop, is logged, and the partial library is stored (`library_runner--refresh--load-all-throws-is-logged-and-the-partial-library-stored`). Only an unparsable file is caught (`...metadata-unparsable-logs-and-skips`).
5. **`getGameInfo(app, true)` keeps the old entry when the reload fails or is skipped** (`library--getgameinfo--force-reload-of-unreadable-file-keeps-old-entry`, `...of-skipped-title-keeps-old-entry`), and merges install fields from the in-memory `installedGames`, so a changed `save_path` stays stale until `refreshInstalled` (`library--staleness--save-path-stale-until-refresh-installed`).
6. **A `.json` file in the metadata folder adds an empty app name** to `allGames`, and `dotted.app.name.json` becomes `dotted.app.name` (`library--loadgamesinaccount--filenames`).
7. **`installed.json` as `null` is logged as corrupted** with a TypeError text, and as an array it is keyed by index (`library--refreshinstalled--null-json-logs-and-is-empty`, `...array-json-is-keyed-by-index`). A third-party entry replaces an installed one of the same name in place and with only `app_name` and `platform` (`...third-party-appended-last-wins`).
8. **`installState(app, false)` throws** a TypeError for a game that was never loaded (`library--installstate--false-for-an-unloaded-game-throws`).
9. **The manifest-less `info` retry runs four times, not three, and the message nests four deep**: the first call, then three retries; the text says "after 3 retries" and each recursion level re-wraps it in `Failed to parse install info for <app> with:` (`library_runner--getinstallinfo--manifest-less-answer-retries-then-throws`, `infoRunnerCalls: 4`). Each level asks `launch_epic_service_offline` again.
10. **`listUpdateableGames` never reports an installed game whose platform has no key in `assets.json`**, silently (`library_runner--listupdateablegames--assets-lacking-the-installed-platform-never-update`); the order of the result follows the assets platform order; third-party installs are not looked at.
11. **`changeGameInstallPath` changes the in-memory install path before the runner answers**, so a failed `move` leaves the new path in memory and only logs (`library_runner--changegameinstallpath--runner-error-is-logged`).
12. **A cloud save folder is empty before install on a Mac title**: `CloudSaveFolder_MAC` is read only when the install platform is `Mac`, so `cloud_save_enabled` is false until installed (`library--loadfile--cloud-save-folder-mac-ignored-when-not-installed`). An empty `ThirdPartyManagedApp` falls back to the provider (`...third-party-provider-fallback`).

## Decisions made overnight

- Case ids follow `library--<function>--<branch>` (and `library_runner--...`); the staleness ids are short for the file name limit (see key-decisions).
- The seeds are generated by the test and checked, not hand typed, so a hand edit of a seed fails the compare run exactly as a hand edit of a golden does.
- `LIBRARY_FLOOR` is 93 and `RUNNER_FLOOR` 34, both constants in the tests; each MANIFEST floor equals its count (the plan asks for at least 40 and 22).
- A throw from the code under test is a recorded result, not a test failure, so each unsafe path is pinned rather than hidden.

## Deviations from Plan

**1. [Rule 3 - Blocking] Staleness case ids are not `library--staleness--<slug>`**
- **Found during:** Task 2
- **Issue:** the slug of the first title of `getGameInfoForceReloadStaleness.test.ts` is 309 characters, and a golden file name may not exceed 255.
- **Fix:** short case ids, and a `STALENESS_TITLES` table that maps each real title to its cases; the test checks the table against the scanned titles (one row per title, every case exists, no row without a title) and then hands `assertCasesCoverTitles` the slugs of the covered titles next to the real ids.
- **Files modified:** `library.oracle.test.ts`
- **Committed in:** Task 2

**2. [Rule 1 - Plan misreading] The retry case records four `info` runs, not three**
- **Found during:** Task 3
- **Issue:** the acceptance line says "exactly three `info` runner calls before the thrown text". The TS runs the command, then retries three times (`retries` goes 3, 2, 1, then the throw), so four runs. A script of three answers would have recorded an unscripted-call failure instead of the TS behaviour.
- **Fix:** recorded as the TS behaves (D-15), `infoRunnerCalls: 4` is in the golden, and the behaviour is listed as D-20 candidate 9.
- **Files modified:** `libraryRunner.oracle.test.ts`
- **Committed in:** Task 3

**3. [Rule 3 - Blocking] Shared rig and seed helpers outside the plan's file list**
- **Found during:** Task 1
- **Issue:** both oracle tests need the same deps, recorders and seed handling; copying them would have diverged.
- **Fix:** `libraryRig.ts` (new), `writeOrCheckSeed` and `syncSeeds` in `harness.ts` with three tests in `harness.test.ts`, and an `error` level in `oracleCommon.ts` `spyLogs` (only the 91-07 progress oracle used it, with the other three levels).
- **Committed in:** Task 1 (and the helper visibility fix in Task 3, so knip reports nothing new)

**Total deviations:** 3 (2 blocking, 1 plan misreading). **Impact:** none on scope; the three files the plan lists are all present.

## Issues Encountered

- `pnpm find-deadcode` still fails only on the findings 91-03 introduced (`meta/legendaryRedact.ts`, `meta/captureLegendaryTranscripts.ts`, already in `deferred-items.md`). None is in this plan's files: the rig's helpers are module-private for that reason.
- The recorded engine and system error texts (a `SyntaxError` from `JSON.parse` is replaced by `<JSON parse error>`; a `TypeError` and an `ENOENT` text are kept) are what Node on macOS prints. The three-OS CI compare is owed (D-32b, nothing is pushed), and a Windows host spells a profile path with backslashes, which the normaliser does not rewrite.
- No live step is owed by this plan.

## Known Stubs

None.

## Threat Flags

None. The tests spawn nothing, read only the disposable profile and committed fixtures, and write only under it; the seeds carry made-up titles, ids and paths (no `/Users/` or `/home/` path, no account field), and the 91-03 leak scan walks them and passes.

## Next Phase Readiness

- 91-12 replays golden/library (and its seeds) from Rust disk readers; 91-13 replays golden/library_runner against the Rust ops, with the argv, env, abort ids and store writes recorded here. The seeds under each slice's `seed/` are the config trees to copy.
- D-20 candidates 1 to 12 are the list a Rust plan files todos from.

## Self-Check: PASSED

- Files: `libraryRig.ts`, `library.oracle.test.ts`, `libraryRunner.oracle.test.ts`, `golden/library/MANIFEST.json`, `golden/library_runner/MANIFEST.json` present.
- Commits `9d6b2db02`, `1dd650c29` and `8487e48b1` are ancestors of HEAD.
- Acceptance: library MANIFEST count 93 == floor 93 (>= 40); library_runner MANIFEST count 34 == floor 34 (>= 22); the absent-app removal case records the last entry gone; every staleness title has a case; the refresh case records `legendary-refresh` and the library store write; the update-check case records `legendary-check-updates`; the retry case records four `info` calls (the plan said three, see deviation 2); `jest.mock(` count over the new files is 0.
- Plan verification: both oracle tests, `legendaryFixtureRedaction.test.ts`, `fakeHomeIsolation.test.ts` and the harness test pass in compare mode; `tsc --noEmit`, eslint and `prettier --check` are clean over the touched sources.

---
*Phase: 91-epic-legendary-runner*
*Completed: 2026-11-29*
