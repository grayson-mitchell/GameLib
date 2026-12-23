---
status: resolved
trigger: "Epic at boot: four 2026-12-11 pending todos (isGameAvailable/getPlaytimeFromRunner called with an empty app name; \"Could not get game info\" for installed Epic titles; legendary library mirror full frame carries games=0 so an offline boot may show no Epic titles; unused Epic isLoggedIn/getEpicGamesStatus native channels). Check which still occur after Phase 99 removed the sidecar, then fix what remains"
created: 2026-12-24T00:00:00Z
updated: 2026-12-24T10:20:00Z
---

## Current Focus

hypothesis: settled per item. A live (latent) and fixed; B gone at boot; C gone; D live and deleted.
test: per item, a source fact plus a test (see Evidence and Resolution)
expecting: nothing further from code; live checks owed are listed under Resolution
next_action: orchestrator merges the branch and closes the four todos

## Symptoms

expected: A boot makes no store call with an empty app name and leaves no unhandled rejection; game info lookups for installed Epic titles hit; an offline boot shows the cached Epic library; no native channel exists without a caller.
actual: |
  Recorded 2026-12-11 on signed v0.15.4/v0.15.5 (sidecar era), in these pending todos, which hold the detail:
  A. 2026-12-11-isgameavailable-and-getplaytimefromrunner-invoked-with-an-empty-app-name.md
  B. 2026-12-11-legendary-could-not-get-game-info-for-installed-titles.md
  C. 2026-12-11-legendary-mirror-full-frame-at-ready-carries-zero-games.md
  D. 2026-12-11-epic-isloggedin-and-getepicgamesstatus-native-channels-have-no-caller.md
errors: "IPC_INVALID_ARGS channel=isGameAvailable paths=0.appName codes=too_small; unhandled-rejection IpcValidationError; Could not get game info for <app>, returning empty object"
reproduction: Boot the app signed in to Epic; for C, boot with Epic offline or the refresh skipped.
started: Seen 2026-12-11. B partly predates 91.2 (v0.15.3 logged 4).

## Eliminated

- hypothesis: the TS router writer (legendaryRouterGame.ts:94) and the TS mirror still run
  evidence: src/backend/storeManagers holds only steam/; 64baf8075b (98.4-08) deleted the router and 5a89d18f11 (98.5-08) deleted the crate library mirrors (mirror.rs, resend_full, full_frame builder). rg for "full frame|resend_full|fn full_frame" finds nothing.
  timestamp: 2026-12-24
- hypothesis: the real profile has Epic entries with an empty app_name
  evidence: store_cache/legendary_library.json holds 20 entries, every app_name non-empty; metadata/ holds 20 files, none named ".json" (and app_names_of drops empty and dotted names anyway, library.rs:155).
  timestamp: 2026-12-24

## Evidence

- timestamp: 2026-12-24
  checked: ~/Library/Logs/GameLib/gamelib.log (2026-12-24 05:38 online dev boot) and gamelib.log.old (2026-12-23 22:29 boot), grep for the A and B lines
  found: no "Could not get game info", no IPC_INVALID_ARGS, no unhandled-rejection; the Epic refresh got 20 games & DLCs
  implication: A and B did not show in two Rust-era boots. Absence of a line is not proof; static trace below.
- timestamp: 2026-12-24
  checked: ~/Library/Logs/GameLib/gate-97.3/prep.gamelib.log lines 87-101 (sidecar era, 2026-12-17)
  found: at the boot, five "Could not get game info" (a65a0..., 54f79..., Emu) and the two isGameAvailable too_small rejections land in the same second, right after Frontend Ready and BEFORE "Game list updated, got 20 games" (3 s later)
  implication: the misses came from a getGameInfo answered from an unfed mirror at boot (the TS router stub), and the renderer then used the stub (app_name "") as card state.
- timestamp: 2026-12-24
  checked: src-tauri/src/game_native.rs:388-398 (object_app_name), :528-536 (is_game_available), crates/gamelib-app/src/game.rs:66-78 (miss_stub)
  found: the native isGameAvailable still rejects an empty appName with invalid_args(too_small), the same rejection the sidecar's zod gave. miss_stub carries app_name "" by design ("not empty, so it goes on to the override attach") and get_game_info_with (game_native.rs:167-196) attaches it and answers it for Epic (title in all_games but entry not loadable), GOG and Amazon (library entry miss).
  implication: an empty name can still reach the renderer from the Rust stub.
- timestamp: 2026-12-24
  checked: src/frontend/hooks/hasStatus.ts:64-211, GameCard/index.tsx:181-190, GamePage/index.tsx:287
  found: callers do `if (newInfo) setGameInfo(newInfo)`, so a stub (truthy) replaces the card's info. hasStatus reads appName from the LIVE prop (`gameInfo.app_name`) but is_installed from `newGameInfo` state, which the sync effect (line 96) only updates AFTER the render. The checkGameStatus effect (line 118) of the render in which the prop became the stub therefore sees appName "" and is_installed true (stale), takes the 'installed' branch and calls handleNonAvailableGames("", runner) -> isGameAvailable({appName:""}). usePlayTime (GamePage/usePlayTime.ts:24,33) calls fetchPlaytimeFromServer(runner, gameInfo.app_name) with no guard and no catch -> getPlaytimeFromRunner paths=1 too_small, the 12-11 todo's second line.
  implication: root cause of A is a stub with an empty name being adopted as card state plus the unguarded, uncaught IPC calls. handleNonAvailableGames has no try/catch around isGameAvailable (constants.ts:126), so the rejection is unhandled.
- timestamp: 2026-12-24
  checked: Rust writers of "Could not get game info" (gamelib-app/src/game.rs:150, gamelib-legendary extra.rs:634, game/mod.rs:96, launch/mod.rs:287) and their callers
  found: game.rs:150 is reached from get_game_info_with only after has_game (Epic fast path, all_games.contains) is true and library_entry (game_info, which LOADS the file on a miss, library.rs:620-650) answers None, i.e. a title held by the account whose file is skipped (UE, mod, mobile-only, unusable shape) or unreadable. extra.rs:634 sits behind the same has_game fast path for the native getExtraInfo. game/mod.rs:96 (game_view) is reached by install, uninstall, update, move, sync_saves and progress_sink; launch/mod.rs:287 by launch. None of them runs for the whole library at boot.
  implication: B cannot fire at boot for a loadable title in the Rust era. Fires only for held-but-unloadable titles (expected skip) or user actions on a title not in the account.
- timestamp: 2026-12-24
  checked: src/frontend/helpers/stores.ts:153-156, library.rs:1460-1494 (refresh), stores.rs LIBRARY, libraryState.ts:188-190,263-289,699-711, refresh_native.rs
  found: the renderer's Epic list is libraryStore.get('library', []) (CacheStore 'legendary_library', lifespan null = never expires, but get() returns the fallback when __timestamp.library is absent). readInitialLibrary and refresh() read that store, not any backend mirror. Rust writes the store only at the end of a successful refresh (library.rs:1486); a skipped list (Epic offline, library.rs:1412) still reloads from the metadata files and rewrites the list; a run error returns before the store write (cache kept); a signed-out profile returns at 1472 (cache kept).
  implication: C is gone as a mechanism: the mirror carried no part of the renderer's Epic list. Needs a test that pins offline/failed-refresh keeps the cache.
- timestamp: 2026-12-24
  checked: rg for getEpicGamesStatus and the native isLoggedIn across src, src-tauri, meta, excluding planning
  found: the invoker src/preload/api/helpers.ts:25 (isLoggedIn) has no consumer; no frontend file calls window.api.isLoggedIn or getEpicGamesStatus; boot_native.rs:460 and signin_dispatch.rs:312 call rpc_legendary_is_logged_in, a different function (legendary_dispatch.rs:400), which stays. Definitions: legendary_native.rs (notes, statics, handlers, tests), native_router.rs:1382,1390, native.ts:608-612, nativeChannels.json:5174,5190, ipcSchemaSnapshot.json:623,1626, ipc_contract.rs.
  implication: D is live code with no caller; delete as the operator decided.
- timestamp: 2026-12-24
  checked: pending 99-*-PLAN.md files (07, 13-27) for the channels, files and stores these items touch
  found: grep for isGameAvailable, getPlaytimeFromRunner, getEpicGamesStatus, legendary_native, isLoggedIn, handleNonAvailableGames, hasStatus, legendary_library, Could not get game info, store_cache found no match in any 99 plan.
  implication: no collision with a pending 99 plan.

- timestamp: 2026-12-24
  checked: src-tauri/crates/gamelib-legendary/tests/boot_library_cache.rs (new, 11 tests over a fake home and a scripted runner)
  found: 11 passed. B: after `library::init` alone, with no refresh, every loadable title is found and no "Could not get game info" line is written; a held title the library skips on purpose (mod, UE namespace) writes exactly one. C: init leaves the cached list untouched; an offline refresh runs no `legendary list` and keeps every title; a failed list keeps them; a signed-out refresh and a run that cannot start return before the store is touched.
  implication: B and C need no code change and are now pinned.
- timestamp: 2026-12-24
  checked: the renderer half of C. src/frontend/helpers/stores.ts CacheStore.get needs `__timestamp.library`; stores.rs opens LIBRARY through CacheView (which stamps it); key names only of the real store_cache/legendary_library.json; src/frontend/state/__tests__/libraryState.test.ts:382-392
  found: the real store has the timestamp and 20 entries; the existing jest test already pins that readInitialLibrary fills epicLibrary from `legendary_library`.
  implication: the cached titles written by Rust are readable by the renderer at boot without any refresh.
- timestamp: 2026-12-24
  checked: library.rs:131-149 (load_games_in_account), :1434-1455 (load_all), :1462-1494 (refresh_bounded), by reading only
  found: a signed-in refresh always ends in set_library(games_list). If the legendary metadata folder were missing or unreadable while user.json is present, that list would be empty and would replace the cached one, online or offline. No GameLib code found that deletes that folder on its own, and the real profile has 20 files for 20 cached titles.
  implication: a limit of C's verdict, not seen in any log and not covered by a test. Left as is.

- timestamp: 2026-12-24
  checked: full jest, after the two fix commits
  found: two reds caused by those commits, both fixed here. ipcDomainCensus pinned 290 declarations (now 288, 383c0ef21e). genI18nGateScope A-17 differed only by the new fetchServerPlaytime.ts (registered, 8e115c8cc9), so on this branch it was not the red already known on main.
  implication: neither red had been run or read before 60b508f933 and 4a291fca6e were committed.
- timestamp: 2026-12-24
  checked: the A frontend tests against the pre-fix constants.ts and a fetchServerPlaytime without its guard and catch
  found: 8 of 10 failed; with the fix all 10 pass.
  implication: the tests detect the defect.

## Resolution

root_cause: |
  A (live, latent): for a title the account holds whose library entry cannot be read, getGameInfo answered a stub with app_name "" (gamelib-app/src/game.rs:66-78, attached and returned by src-tauri/src/game_native.rs get_game_info_with). GameCard, GamePage and hasStatus adopted any truthy answer, so the next render called isGameAvailable({appName: ""}) and getPlaytimeFromRunner(runner, ""). The native channels refuse an empty name and nothing caught the rejection. In the sidecar era the unfed boot mirror produced the stub on every boot; no Rust-era boot log shows it.
  B (gone): the boot misses came from the TypeScript router answering from an unfed mirror. 64baf8075b deleted the router and 5a89d18f11 the mirrors. The Rust lookup loads the title's file on a miss (library.rs:620-650). The line now appears only for a held title the library skips on purpose, or for a user action on a title that is not in the account.
  C (gone): the zero-game frame was the mirror's, now deleted. The renderer's Epic list is the legendary_library store (src/frontend/helpers/stores.ts:153, libraryState.ts:188), which an offline, skipped or failed refresh keeps.
  D (live): the native isLoggedIn and getEpicGamesStatus channels had no caller.
fix: |
  A 4a291fca6e: getGameInfo answers null for the stub; handleNonAvailableGames and the new fetchServerPlaytime send nothing for an empty name and catch and log a rejection; hasStatus, GameCard and GamePage keep their entry when the answer has no name. 8e115c8cc9 registers the new file in the i18n gate scope.
  B, C 2af14f14d3: tests only, no code change.
  D 60b508f933: both channels deleted (handlers, registrations, types, isLoggedIn invoker, notes, tests); getUserInfo and rpc_legendary_is_logged_in kept. 383c0ef21e corrects the declaration census.
verification: |
  cargo fmt --all --check clean; clippy -D warnings clean on gamelib-legendary (harness), gamelib-shell and gamelib-app, all targets.
  cargo test: gamelib-legendary (harness) all passed, including the 11 new; gamelib-shell and gamelib-app all passed (2171 in the shell's main suite, 2 ignored).
  Full jest before 8e115c8cc9: 13320 passed, 29 skipped, 1 failed (A-17). Full jest after it: 13266 passed, 29 skipped, 55 failed, all 55 in callbackRegistryHost.test.ts (`FAIL buffer_zeroed`). That suite passed in the run before and 3 of 3 times alone; the branch touches no bridge file and lacks main's 240d053d63, which fixes this harness failing on address bytes. So no single full run was fully green.
  codecheck exit 0, check:ipc-contract up to date, lint 0 errors, prettier clean, find-deadcode PASS.
  Not tested: the one-line name guards inside hasStatus, GameCard and GamePage have no test of their own. A was never reproduced in a running app.
live_checks_owed: |
  1. A and B, online: start with `pnpm tauri:dev` signed in to Epic, wait for the library, open one installed Epic game's page. In ~/Library/Logs/GameLib/gamelib.log expect no "too_small", "isGameAvailable failed", "getPlaytimeFromRunner failed" or "Could not get game info" line for that boot.
  2. C, offline: with the Epic titles showing, close the app, turn the network off, start it again, check that the Epic titles are listed, then turn the network back on.
merge_note: |
  Against main e96608023e there is one text conflict, in meta/__tests__/genI18nGateScope.test.ts: keep both dated notes. Both sides moved the pinned counts to 374 and 500, so git keeps those, but the merged lists hold 375 and 501. Set 374 to 375 and 500 to 501 inside describe('--rewrite-scope guard'), and make this session's note read 500 -> 501 and 374 -> 375. No pending 99 plan names the channels or files touched here (checked at 0dd92027d3).
prevention: |
  A: nothing tested a nameless answer; now the Rust stub test, handleNonAvailableGames.test.ts and fetchServerPlaytime.test.ts do.
  B, C: no test covered a boot without a refresh; boot_library_cache.rs does.
  D: getEpicGamesStatus had no invoker for knip to see and isLoggedIn sat in knip's baseline; the two exact counts (229 floor, 288 declarations) now reflect the deletion. No gate detects a native channel that has no caller.
files_changed:
  - src-tauri/src/game_native.rs
  - src-tauri/src/legendary_native.rs
  - src-tauri/src/native_router.rs
  - src-tauri/src/ipc_contract.rs
  - src-tauri/crates/gamelib-legendary/tests/boot_library_cache.rs
  - src/common/types/ipc/native.ts
  - src/common/types/ipc/nativeChannels.json
  - src/common/types/ipc/ipcSchemaSnapshot.json
  - src/preload/api/helpers.ts
  - src/frontend/hooks/constants.ts
  - src/frontend/hooks/hasStatus.ts
  - src/frontend/screens/Game/GamePage/index.tsx
  - src/frontend/screens/Game/GamePage/usePlayTime.ts
  - src/frontend/screens/Game/GamePage/fetchServerPlaytime.ts
  - src/frontend/screens/Library/components/GameCard/index.tsx
  - src/frontend/hooks/__tests__/handleNonAvailableGames.test.ts
  - src/frontend/screens/Game/GamePage/__tests__/fetchServerPlaytime.test.ts
  - meta/genIpcContract.ts
  - meta/knip-baseline.txt
  - meta/i18nForkTouchedFiles.json
  - meta/i18nGateScope.json
  - meta/__tests__/nativeChannelOwnership.test.ts
  - meta/__tests__/ipcDomainCensus.test.ts
  - meta/__tests__/genI18nGateScope.test.ts

## Live verification (2026-12-24)

Both owed checks passed on the dev build of `9d0e5487b4`: online boot 10:31 (A, B), offline boot 10:32:52 (C, Epic games listed).
