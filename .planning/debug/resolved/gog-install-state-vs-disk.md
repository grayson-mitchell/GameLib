---
status: resolved
trigger: "Library install state disagrees with disk: Racine shows not installed, Bloody Hell's path is broken — from todo .planning/todos/pending/2026-11-24-library-install-state-disagrees-with-disk-racine-bloody-hell.md"
created: 2026-12-12
updated: 2026-12-12
---

## Current Focus

hypothesis: CONFIRMED (no code defect in the install-state writers). `gog_library.json` never carries install state by design; installed state is an overlay of `installed.json` computed at read time (backend `loadLocalLibrary`/`getListOfGames`/`getInstallAndGameInfo`, renderer `loadGOGLibrary`). The 87-59 "Racine shows not installed" was inferred from the cache file's `is_installed:false`, which is the value for EVERY installed GOG title (Balrum too). The only real gap is "no on-load mark for a recorded folder that is missing", and Phase 92 plan 92-18 Task 3 already owns it as the D-09 delta in the Rust GOG library.
test: (done) read all writers/readers; replayed the renderer overlay over the live files; ran libraryState.test.ts + gog library.test.ts (82/82 pass); cross-checked 92-RESEARCH.md D-09 and the 92-09 TS-oracle goldens (overlay--darwin--missing-install-folder*, numeric-id-installed).
expecting: n/a
next_action: none — resolved as diagnosed (no code change). User reported Racine absent from the library entirely; cause found: Racine is on the user's hidden-games list (store/config.json games.hidden), hidden by the user during earlier testing (confirmed 2026-12-12). Missing-folder gap stays with 92-18 Task 3.

## Symptoms

expected: A GOG game listed in `gog_store/installed.json` whose folder exists shows as installed in the library. A game whose recorded install folder is missing is reconciled (shown not installed, or flagged as missing) rather than silently left in an inconsistent state.

actual: (live profile, checked 2026-12-12, `~/Library/Application Support/gamelib/`)
- Racine (GOG appName 1192621307): `gog_store/installed.json` has it with install_path `~/Games/GameLib/Racine`; that folder exists (mtime Nov 21). `store_cache/gog_library.json` has `is_installed: False` → library shows it not installed.
- Bloody Hell (GOG appName 1542190742): `installed.json` install_path `~/Games/GameLib/Bloody Hell`; on disk only `~/Games/GameLib/Bloody Hell x` exists (Nov 7). The user confirms the " x" rename was by hand during an earlier test cycle — NOT a code defect. Library cache also says `is_installed: False`. Treat Bloody Hell only as the "recorded folder missing" case: decide how GameLib should react (reconcile on load).
- Note the original todo had the Bloody Hell direction reversed; the above is the actual state.

errors: none reported

timeline: observed in the 87-59 live gate (2026-11-24); profile predates Phase 87. Unknown which build/action produced the disagreement.

reproduction: open GameLib with this profile; Racine shows not installed. Root-cause target: which writer updates gog_library.json `is_installed` after install (and on load/refresh) and why Racine stayed false; then make the library reconcile installed state against installed.json + disk on load.

constraints:
- No users yet: no back-compat/migration shims needed (memory: no-users-yet-no-back-compat).
- Read Skill("gamelib-conventions") before spawning processes / adding tasks; run test/build output filtered (`| tail -40`).
- Do not hand-edit the user's live profile files to "fix" the symptom; fix the code. Do not rename the user's Bloody Hell folder.

## Eliminated

- hypothesis: "a GOG writer is supposed to flip `is_installed` in gog_library.json after an install and missed Racine" (the todo's premise)
  evidence: library.ts refreshPass line 708 "Create new object to not write install data into library store": the persisted entry is NEVER given install state (only the in-memory copy `copyObject` is). Live data: ALL 9 non-redist entries in gog_library.json are `is_installed:false`, including Balrum (installed, in installed.json, /Users/.../testmove/Balrum.app) and both backups (v1/v2 Nov 14). Only `gog-redist` is true. So `False` in the file is the normal state of every installed GOG title, not a Racine defect.
  timestamp: 2026-12-12

## Evidence

- timestamp: 2026-12-12
  checked: live profile gog_store/installed.json, store_cache/gog_library.json, ~/Games/GameLib
  found: installed.json lists Balrum (testmove/Balrum.app), Bloody Hell (~/Games/GameLib/Bloody Hell), Racine (~/Games/GameLib/Racine). Racine dir exists with goggame-1192621307.info (buildId matches installed.json). Bloody Hell dir absent, only "Bloody Hell x". gog_library.json: Racine/Bloody Hell/Balrum all `is_installed:false`, `install:{is_dlc:false}`, `folder_name:""`.
  implication: file-level false is by design (see Eliminated). folder_name "" for installed titles is a separate loss (cache clear drops it; getInstallInfo re-adds).

- timestamp: 2026-12-12
  checked: how installed state reaches the renderer
  found: backend: refreshInstalled() loads installed.json into installedGames Map; loadLocalLibrary()/refreshPass overlay it onto the in-memory library; getListOfGames/getInstallAndGameInfo overlay as copies. Renderer: libraryState.ts loadGOGLibrary() (line 185) overlays gogInstalledGamesStore 'installed' by appName onto gogLibraryStore 'games' (is_installed=true, install=...), re-derived by LIBRARY_FOLLOWERS when either store changes (landed c4dc3df273, 2026-11-22).
  implication: with Racine in installed.json and in gog_library.json the renderer derivation yields installed. Static read only so far; not yet run.

- timestamp: 2026-12-12
  checked: existing reaction to "recorded folder missing"
  found: (1) frontend hasStatus.ts installed branch -> handleNonAvailableGames (hooks/constants.ts:125) -> window.api.isGameAvailable (GOG games.ts:1763: is_installed && existsSync(install_path)); false => status 'notAvailable' ("Game not available") and appName pushed on localStorage `nonAvailableGames`, which filterEngine hides from the grid by default (showNonAvailable 'off'); reconcileNonAvailableGames heals stale entries. (2) GOG launch(): `!existsSync(install_path)` -> askForceUninstall (Rust dialog) -> manager forceUninstall.
  implication: Bloody Hell (missing folder) already has a defined, non-destructive reaction: flagged not-available + force-uninstall prompt at launch. Auto-deleting the record on load would wipe installs whenever an external drive is unmounted.

- timestamp: 2026-12-12
  checked: operator history of the claim (87-HUMAN-UAT.md:111,185; 87-RERUN-1: "Racine missing on disk"; 87-RERUN-2: "Racine's install directory now exists")
  found: the 87-59 line says "gog_library.json says is_installed: False, so the library hides it" - i.e. inferred from the file. Racine's directory was moved away and back during later rerun cycles (hand-manipulated profile). Not a recorded UI observation of an install-state mismatch.
  implication: the "shows not installed" claim is probably an inference from the file premise; a hidden entry is also explained by a stale localStorage nonAvailableGames entry (folder missing at that moment).

- timestamp: 2026-12-12
  checked: install/launch history of Racine in the app (~/Library/Logs/GameLib/games/1192621307_gog/install.log, launch.log)
  found: installed through the app 2026-11-21 22:02:43 (gogdl download ... --platform windows --path ~/Games/GameLib), launched twice from the app at 22:03:57 and 22:08:35 ("Installed in: /Users/graysonmitchell/Games/GameLib/Racine"). installed.json mtime Nov 22 18:01 is the loadLocalLibrary rewrite on a later refresh.
  implication: the app treated Racine as installed (a launch needs is_installed + install_path) three days before the 87-59 file inspection.

- timestamp: 2026-12-12
  checked: store layer returns clones (backend/stores/mirrorCell.ts get -> cloneJson) so getInstallAndGameInfo's `game.is_installed = true` cannot leak into the persisted array
  found: no code path persists install state for a library entry (only the `gog-redist` pseudo entry is true)
  implication: no hidden writer of `is_installed` exists to be "fixed"

- timestamp: 2026-12-12
  checked: tests at HEAD: `npx jest src/frontend/state/__tests__/libraryState.test.ts src/backend/storeManagers/gog/__tests__/library.test.ts`
  found: 2 suites, 82/82 pass, including "readInitialLibrary ... merges installed GOG games" (a persisted entry with no install data + an installed.json record -> is_installed true, install = record) and the getListOfGames overlay tests (quick 261128-r50).
  implication: the overlay contract is already pinned for both the renderer and the backend list.

- timestamp: 2026-12-12
  checked: live-file replay of libraryState.ts loadGOGLibrary overlay (python, lines 188-198 verbatim) + disk existence
  found: Racine -> installed, folder exists (AVAILABLE); Balrum -> installed, exists (AVAILABLE); Bloody Hell -> installed, folder missing (flagged NOT AVAILABLE by the existing handleNonAvailableGames path, hidden from the grid by default, launch asks askForceUninstall).
  implication: current logic yields the expected end state for all three; the missing folder is the user-visible "game not available" state, not a silent inconsistency.

- timestamp: 2026-12-12
  checked: .planning/phases/92-gog-amazon-and-sideloaded-runners (92-RESEARCH.md D-09 + Pitfall 2, 92-CONTEXT.md D-09, 92-18-PLAN.md Task 3, 92-PLAN-OUTLINE.md:33,86, golden/library/overlay--darwin--*.json, deltas.json = {})
  found: this todo is folded into Phase 92 as D-09. 92-RESEARCH reached the same conclusion independently (misread cache; Bloody Hell is an external " x" rename). 92-09 recorded the TS oracle for the exact Bloody Hell shape (missing-install-folder, missing-install-folder-refresh) and the numeric-id/empty-folder_name overlay cases. 92-18 Task 3 lands the one deliberate delta `gog-library-reconciles-install-state-and-marks-missing-folder` (overlay both ways; a missing folder is marked in `missingInstallFolders` with a Warning "gog library: install folder missing for"; path never rewritten; a stale persisted `is_installed:true` absent from installed.json reads not installed), D-09 last, then annotates this todo. The Rust library slice today is a 61-line stub (92-18/92-19 not yet executed; HEAD is at 92-15).
  implication: the fix has an owner, a spec and a golden oracle. A TS edit now would diverge from the recorded oracle and be deleted by Phase 92 anyway; implementing 92-18's overlay out of order is outside this session.

- timestamp: 2026-12-12
  checked: user report "Racine is not visible in library at all"; store/config.json
  found: `games.hidden` = [{"appName":"1192621307","title":"Racine"}] (the only hidden entry). The library omits hidden games entirely, which is why Racine showed neither Play nor Install. User confirmed they hid it themselves during earlier testing.
  implication: the "Racine not shown" symptom is the user's own Hide, not install-state logic. Unhide via the library's show-hidden filter.

## Resolution

root_cause: Two misreadings plus a user-hidden game, no writer defect. (0) Racine was absent from the library because the user hid it during earlier testing (`store/config.json` games.hidden; user-confirmed 2026-12-12). (1) `store_cache/gog_library.json` is by design a pure metadata cache: refreshPass builds `gamesObjects` from `gogToUnifiedInfo` and only the in-memory `copyObject` gets `is_installed`/`install` ("Create new object to not write install data into library store", library.ts:708); the store layer hands out clones, so nothing persists install state. Installed state is an overlay of `gog_store/installed.json` (by `appName`) computed at every read in the backend and in the renderer's `loadGOGLibrary`. So `is_installed:false` in the file is the normal value for every installed GOG title (Balrum too) and says nothing about what the app shows; the 87-59 note inferred a UI symptom from the file. (2) Bloody Hell's " x" folder is a hand rename (user-confirmed), so installed.json correctly points at a path that no longer exists; the app's existing reaction is to keep the record, report the game as not available (isGameAvailable false -> `notAvailable` status, `nonAvailableGames` list, hidden from the grid by default) and ask at launch whether to force-uninstall. The one real gap (nothing marks a missing recorded folder at load time, and the hidden state has no visible chip) is the planned Phase 92 D-09 delta in the Rust GOG library (92-18 Task 3).
fix: none applied, deliberately. Owned by 92-18 Task 3 (Rust `gamelib-gog` library overlay + `missingInstallFolders` mark, golden-gated). No profile file was edited; Bloody Hell's folder was not renamed.
verification: static trace of every reader/writer; live-file replay of the renderer overlay (all three titles end in the expected state); jest 82/82 (libraryState + gog library); app logs show Racine installed and launched 2026-11-21; independent agreement with 92-RESEARCH D-09. Live: user reported Racine absent from the library; traced to games.hidden and user-confirmed as their own Hide.
files_changed: []
