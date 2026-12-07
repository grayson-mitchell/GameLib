---
status: diagnosed
trigger: "gog-cloud-saves-buttons-disabled: On an installed GOG game with cloud saves (Balrum, native macOS build), Sync now and Open saves folder on the game page Install tab are greyed out (UAT 100 test 8)"
created: 2026-11-22T19:30:00+13:00
updated: 2026-11-22T19:45:00+13:00
---

## Current Focus

hypothesis: CONFIRMED. cloudSavesPathMissing() returns true for a GOG game whose per-game `gogSaves` setting is empty. `gogSaves` is only ever populated by opening the per-game settings dialog (Cloud Saves Sync section). Balrum had never had it populated, so both FactActions render aria-disabled.
test: n/a (diagnose-only)
expecting: n/a
next_action: return ROOT CAUSE FOUND to caller (goal: find_root_cause_only; no fix applied)

## Symptoms
<!-- Written during gathering, then IMMUTABLE -->

expected: Install tab Cloud saves row reads Auto-sync on or Manual; Sync now (menu) opens a 4-command menu (Download, Upload, Force download, Force upload); Open saves folder opens Finder at the save folder.
actual: "fail: Balrum sync now and open save folder visible, but greyed out"
errors: None reported (operator did not report the tooltip text)
reproduction: UAT test 8. Balrum: GOG appName 1769415595, platform osx, install path /Users/graysonmitchell/Games/testmove/Balrum.app (moved there in test 6). store_cache/gog_library.json cloud_save_enabled true.
started: Discovered during UAT 2026-11-22.

## Eliminated

- hypothesis: A long action is stuck after the Move in test 6 (is.moving or similar), so the gate disables the buttons
  evidence: gate for Open saves is `unaffected(isInstalled && cloudSavesAvailable)` (installActionGates.ts:161); `unaffected` returns `live` ({show:true, disabled:false}) and never reads `is`/active. A stuck long action could grey Sync now (`conflicting`) but cannot grey Open saves folder. The operator saw BOTH greyed, so the common cause cannot be the gate.
  timestamp: 2026-11-22T19:35+13:00

- hypothesis: Stale or different build; the operator ran code that differs from phase/100-gap-closure
  evidence: CloudSavesSync.tsx has one Phase 100 commit (cd3bd0093, 2026-11-21 23:25 +1300) and the installed app was built 2026-11-22 16:20, after it. installActionGates.ts / cloudSync.ts unchanged by the gap-closure work for this path.
  timestamp: 2026-11-22T19:38+13:00

- hypothesis: GOG saves locations are never computed for a native macOS game
  evidence: getDefaultGogSavePaths (src/backend/save_sync.ts:128) handles native (`game.isNative()` -> getShellPath/realpath) and produced a correct macOS location when invoked: log line `(18:57:31) 1769415595: Setting gogSaves to [{"location":"/Users/graysonmitchell/Games/testmove/Balrum.app/Contents/Resources/game/files/saves","name":"saves"}]`. The computation works; it is just never triggered from the game page.
  timestamp: 2026-11-22T19:40+13:00

- hypothesis: The Move (test 6) rewrote / cleared gogSaves
  evidence: pre-move-era backup GamesConfig/1769415595.v1.20261118T165248039Z.bak.json has no gogSaves key at all (never had one), and no log line shows a gogSaves write other than the 18:57:31 one. gogSaves was empty before the Move too; the Move is incidental.
  timestamp: 2026-11-22T19:40+13:00

## Evidence

- timestamp: 2026-11-22T19:32+13:00
  checked: src/frontend/screens/Game/GamePage/components/CloudSavesSync.tsx lines 90-94, 197-207, 216-225
  found: `pathMissing = cloudSavesPathMissing({runner, savesPath, gogSaves})`. Sync now: `disabled={gates.syncNow.disabled || pathMissing}`. Open saves folder: `disabled={gates.openSaves.disabled || pathMissing}`. Disabled FactAction = aria-disabled + early-return click handler (FactRow.tsx:60-100), title = disabledReason ("Set a saves folder in ⚙ → Cloud Saves Sync first." for the pathMissing case).
  implication: pathMissing is the only condition that can disable Open saves folder; it must be true for the operator to see both greyed.

- timestamp: 2026-11-22T19:33+13:00
  checked: src/frontend/screens/Game/GamePage/actions/cloudSync.ts:51-64
  found: `cloudSavesPathMissing` = `(legendary && savesPath === '') || (gog && !gogSaves.some(save => save.location))`. `gogSaves` comes from `useSetting('gogSaves', [])` -> SettingsContext.getSetting -> `config[key] ?? fallback` (useSettingsContext.ts readSetting), where config is requestGameSettings(appName). Empty/absent gogSaves therefore yields true for every GOG game.
  implication: any GOG game whose GamesConfig has no gogSaves with a non-empty location is treated as "no saves folder".

- timestamp: 2026-11-22T19:36+13:00
  checked: ~/Library/Application Support/gamelib/GamesConfig/1769415595.json (read-only) and its .v1 backup
  found: Today's file (mtime 18:57:31) has gogSaves [{location ".../testmove/Balrum.app/Contents/Resources/game/files/saves", name "saves"}]. The backup (Nov 18/19) has NO gogSaves key.
  implication: gogSaves did not exist in Balrum's config until 18:57:31 today.

- timestamp: 2026-11-22T19:37+13:00
  checked: ~/Library/Logs/GameLib/gamelib.log.old lines 1732-1846
  found: Game page mounted 18:56:45 (ExtraGameInfo fetches for Balrum). 18:57:19 "Got install info from cache for 1769415595" (settings dialog opened). 18:57:31 "1769415595: Setting gogSaves to [...]" (12 s later, written by the Cloud Saves Sync section's effect). No other gogSaves write exists in either log.
  implication: At the time the operator first looked at the Install tab (about 18:56:45 to 18:57:19), gogSaves was empty -> pathMissing true -> both buttons greyed. The write at 18:57:31 happened because the operator opened ⚙ -> Cloud Saves Sync (the second half of test 8's `expected:`); that opened section is the ONLY thing that populates gogSaves.

- timestamp: 2026-11-22T19:38+13:00
  checked: src/frontend/screens/Settings/sections/SyncSaves/gog.tsx:50-72 and legendary.tsx:49-67
  found: GOGSyncSaves has `useEffect(() => { getDefaultSavePath(appName,'gog',gogSaves) ... setGogSaves(locations) }, [retry])` and LegendarySyncSaves has the equivalent for savesPath. These run only when the per-game ⚙ dialog's Cloud Saves Sync section is mounted. Nothing on the game page, in install, or in launch calls getDefaultSavePath.
  implication: the only writer of gogSaves/savesPath is a UI section the user must open; a game that has never had that section opened has no saves path persisted.

- timestamp: 2026-11-22T19:40+13:00
  checked: git show cd3bd0093^:src/frontend/screens/Game/GamePage/components/CloudSavesSync.tsx (pre-Phase-100)
  found: Old code had the SAME predicate, named `disableItem`: `(legendary && savesPath === '') || (gog && !gogSaves.some(save => save.location))`, applied to the four sync MenuItems and Open Saves Folder. Old executeSync ALSO already had the unreachable fallback `if (!locations.length) locations = await getDefaultSavePath(...,'gog',[])` / `if (!path) path = await getDefaultSavePath(...,'legendary',[])`. But the whole menu rendered only when `enableQuickSavesMenu` (default false; Balrum's config has `enableQuickSavesMenu: false`), as a hover popover.
  implication: not a logic regression. Phase 100 (D-03) ported the predicate faithfully (cloudSync.ts doc: "the old `disableItem`", plan 100-05) and removed the opt-in toggle, so the previously-hidden dead-end is now on screen for every GOG/Epic game by default.

- timestamp: 2026-11-22T19:41+13:00
  checked: src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx:95-99; launcher.ts:228-255
  found: The Auto-sync saves switch uses the same `cloudSavesPathMissing` (`autoSyncNeedsFolder`). Launch-time auto-sync passes the persisted `gogSaves` (default []) to game.syncSaves, which loops over the list (gog/games.ts:1080), so an empty list syncs nothing.
  implication: the same unpopulated-path state also disables the Auto-sync switch and makes launch-time auto-sync a silent no-op; fixing only the two buttons leaves those.

- timestamp: 2026-11-22T19:42+13:00
  checked: cloudSync.test.ts:64-97 and 100-05-PLAN.md
  found: unit tests pin `gog` + empty gogSaves -> missing only for `[gogLocation('')]`; no test covers empty `[]` with the fallback. Plan 100-05 line 152 pins "gog with one location -> false"; the plan treated the predicate as a faithful port. No plan decision addresses an unpopulated saves path.
  implication: the gap is unexamined, not a deliberate design choice.

## Resolution

root_cause: |
  Two contributing conditions (AND-gate fired):
  (1) DATA/STATE: a GOG game's per-game `gogSaves` setting (and a Legendary game's `savesPath`) is empty until the user opens ⚙ -> Cloud Saves Sync, whose effect (SyncSaves/gog.tsx:50-72, legendary.tsx:49-67) is the only code that calls getDefaultSavePath and persists the result. Balrum's GamesConfig had no gogSaves key until 18:57:31 on 2026-11-22, when the operator opened that section during test 8 (log: "Setting gogSaves to ...").
  (2) CODE: cloudSavesPathMissing (actions/cloudSync.ts:51-64), carried over unchanged from the old `disableItem`, treats empty gogSaves / empty savesPath as "no saves folder" and CloudSavesSync.tsx:197 / :216 pass `disabled={... || pathMissing}` to both FactActions (and IntegrationRows.tsx:95 uses it for the Auto-sync switch). So both buttons render aria-disabled (greyed) with tooltip "Set a saves folder in ⚙ -> Cloud Saves Sync first." even though executeCloudSync already knows how to resolve the default path on demand (cloudSync.ts:89-97 and 107-114), a branch the UI makes unreachable.
  Not a Phase 100 logic regression (identical predicate pre-existed as `disableItem`), but Phase 100 made it a default-visible dead end: the old UI was hidden behind enableQuickSavesMenu (default off) and D-03 removed that toggle. The Move in test 6 is incidental; gogSaves was never set before it either.
fix: (not applied; diagnose-only)
verification: (not applicable)
files_changed: []
