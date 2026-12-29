---
phase: 100-game-page-without-the-menu
reviewed: 2026-12-29T00:00:00Z
depth: standard
files_reviewed: 20
files_reviewed_list:
  - src-tauri/crates/gamelib-gog/src/library/gamesdb.rs
  - src-tauri/crates/gamelib-gog/src/library/install_info.rs
  - src-tauri/crates/gamelib-gog/src/library/refresh.rs
  - src-tauri/crates/gamelib-gog/src/saves/save_path.rs
  - src-tauri/crates/gamelib-legendary/src/game/save_path.rs
  - src-tauri/crates/gamelib-shortcuts/src/lib.rs
  - src-tauri/crates/gamelib-shortcuts/src/steam/mod.rs
  - src-tauri/src/shortcuts_dispatch.rs
  - src-tauri/src/shortcuts_native.rs
  - src-tauri/src/sideload_dispatch.rs
  - src/common/types/ipc/native.ts
  - src/frontend/screens/Game/GamePage/actions/cloudSync.ts
  - src/frontend/screens/Game/GamePage/actions/installActionGates.ts
  - src/frontend/screens/Game/GamePage/actions/useSteamShortcut.ts
  - src/frontend/screens/Game/GamePage/components/CloudSavesSync.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/OptInDlcRows.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/index.tsx
  - src/frontend/screens/Settings/sections/SyncSaves/gog.tsx
  - src/frontend/screens/Settings/sections/SyncSaves/legendary.tsx
findings:
  critical: 1
  warning: 5
  info: 6
  total: 12
  necessity: 2
status: issues_found
---

# Phase 100: Code Review Report

**Reviewed:** 2026-12-29
**Depth:** standard
**Files Reviewed:** 20
**Status:** issues_found

Round 5, focused on changes since e2bd47f6c6 (plans 100-22 to 100-25). The round-4 report stays available in git.

## Summary

The nine targeted findings are fixed as they were written. The hazard behind CR-03 is still reachable by other routes (CR-04): a sync chosen on the Install tab is never checked against the sync gate at the moment it actually starts.

For the large Rust files I read the changed regions and the code they call, not every line. I ran no tests or builds, and nothing was reproduced in the running app. Each finding says whether it was confirmed by reading the whole path or rests on an inference.

### Verdicts on the nine

| Id | Verdict | Evidence |
|----|---------|----------|
| CR-03 | Fixed as filed; the hazard survives as CR-04 | The sync failure's Retry carries the gate (`CloudSavesSync.tsx:231-232`), and so does a folder failure's Retry that would repeat a sync (`CloudSavesSync.tsx:214-215`) |
| WR-09 | Fixed | `installActionGates.ts:169`; `InstallTab/index.tsx:89`; `OptInDlcRows.tsx:192`, `:240`, `:273-274`, `:311-312` |
| WR-10 | Fixed | A `null` or rejected re-read keeps `info` and marks the DLC unchecked (`OptInDlcRows.tsx:138-150`, `:168`) |
| WR-11 | Fixed | Logging goes through `reportRowActionFailure` after the state is reset (`OptInDlcRows.tsx:138-141`, `:220-234`); a 10 s fallback ends an unseen change (`:176-183`). Still not on `useRowAction`, with the reason recorded in the header, which I accept |
| WR-12 | Fixed | A separate `lastSync` state drives the sync Retry (`CloudSavesSync.tsx:112`, `:227-230`) |
| WR-13 | Fixed | Open saves folder runs under `openRow` and reads busy (`CloudSavesSync.tsx:162`, `:283`). The remount case is part of WR-16 |
| WR-14 | Fixed | GOG: `gamesdb.rs:507`, `:519`, `gog/saves/save_path.rs:537`. Epic: `legendary/game/save_path.rs:278`. Frontend: only `'none'` disables (`cloudSync.ts:204-212`), Auto-sync can always be switched off and its Retry enables rather than toggles (`IntegrationRows.tsx:168`, `:250`). Both settings pages catch the rejection (`gog.tsx:69-78`, `legendary.tsx:64-79`) |
| WR-15 | Fixed | `steam/mod.rs:463-564` answers a bool, carried through `lib.rs` and `shortcuts_native.rs:295-308`; the switch stays on and fails the row on `false` (`useSteamShortcut.ts:66-77`) |
| IN-13 | Fixed | `installTabRows.test.tsx` now has the gate cases (`:1241`), the unchecked re-read cases (`:1349`) and the throwing-log cases (`:1466`) |

WR-09, WR-10, WR-11 and IN-13 are fixed and have no heading below, and neither do CR-03 and WR-12 to WR-15. WR-16, WR-17, IN-12, IN-14, IN-15, IN-16 and IN-17 still stand and are restated under their original headings. I did not re-assess the older open ledger rows (WR-01, WR-03, WR-06 to WR-08, IN-01 to IN-11).

### The forced-sync dialog and the open Sync menu

Yes, a sync can still start from both, and nothing downstream stops it. The menu items are disabled only by `pathMissing || isSyncing`, the dialog's Yes button calls `runSync` directly, and `runSync` reads no gate. The backend checks only connectivity, the path and credentials. A game launch or a queued update can happen while either is open. A Move cannot be started from the GameLib window while either covers the page, but it can be during the saves-folder lookup that follows. Details in CR-04.

## Critical Issues

### CR-04: A sync chosen before the game starts or a move begins still runs, because the gate is never checked when the sync starts

**File:** `src/frontend/screens/Game/GamePage/components/CloudSavesSync.tsx:110-127`, `:147`, `:318`
**Issue:** `gates.syncNow` is read only when the buttons render. `runSync` awaits `paths.ensure()` and then calls `executeCloudSync` without looking again. The row's busy state is local, so no game status is sent: `is.syncing` stays false, and Play (`MainButton.tsx:50-57`), Move and Uninstall stay live.

Three routes reach it:

1. **Saves folder not yet known (no outside event needed).** On an Epic or GOG game with cloud saves and no saved folder, choose Sync now ▾ → Download. The row reads "Syncing…" while the lookup runs (for Epic, a Wine prefix check and a legendary run). Press Play, or start a Move. When the lookup returns, the download runs against the save folder of the running game, or during the move.
2. **Forced-sync dialog.** Choose Sync now ▾ → Force download. With the confirmation open, start the game from the tray's recent list or a desktop shortcut, or let a queued update start. Press Yes. Local saves are erased and replaced while the game runs.
3. **Open menu.** Same as 2 with the menu open: its items stay enabled.

Nothing downstream refuses it. `sync_reply` (`runner_misc_native.rs:238-270`) checks only that Epic and the app are online. `gog_sync_saves` checks the direction, credentials and platform; `legendary_sync_saves` checks the path. A held abort-id claim does not refuse the run: it is registered under a derived id (`call_runner.rs`, `registered_id_for`).

The result can be lost or overwritten local or cloud saves. This breaks D-11.

Confirmed by reading the full path for all three routes. That the dialog or menu stays up through an outside launch is inferred from there being no code that closes it on a status change.

**Fix:** Check the current gate at the point of no return, and disable the menu items.
```tsx
const syncGate = useRef(gates.syncNow)
syncGate.current = gates.syncNow

// in runSync
if (syncGate.current.disabled) return
const found = await paths.ensure()
if (!found.found || syncGate.current.disabled) return

// menu
disabled={gates.syncNow.disabled || pathMissing || isSyncing}
```
Show the gate's reason when a sync is dropped. That alone does not stop Play being pressed after a sync has started, so also have the manual sync paths send `syncing-saves` / `done` (or refuse a launch and a move while a sync runs). Add tests: the gate closes during the lookup, and with the dialog open; `executeCloudSync` is not reached.

## Warnings

### WR-16: Switching tabs drops every row's pending state, so an action still running can be started again

**File:** `src/frontend/components/UI/TabPanel/index.tsx:19` (effect on `IntegrationRows.tsx:45-53`, `useSteamShortcut.ts:30-33`, `CloudSavesSync.tsx:52-53`, `OptInDlcRows.tsx:98-100`)
**Issue:** Unchanged. `TabPanel` renders its children only while active, so leaving the Install tab unmounts `InstallTab` and its in-flight state. On return during a slow call the switch shows the old position and is not inert, so a second add or remove can be sent. A manual sync sends no `syncing-saves` status, so `Sync now` is live again too. Open saves folder clicked, tab left and re-entered, then clicked again joins the same lookup and opens the folder twice. A failure that arrives while the tab is away is never shown.

Confirmed from the code; whether the runner layer refuses a second identical sync was not checked.
**Fix:** Hold pending and failed state per `appName` and action in a store (as `useRawMiss` already does), or keep `InstallTab` mounted and hide it.

### WR-17: Impossible-state guard — the three switches add invoke-timeout branches that cannot run

**File:** `src/frontend/screens/Game/GamePage/actions/useSteamShortcut.ts:94-97`, `:113-129` (also `shortcutsToggle.ts:81`, `RunsForMeToggle.tsx:66`)
**Category:** necessity
**Issue:** Unchanged. `isInvokeTimeout` matches `sidecar invoke timed out`. A search of `src` and `src-tauri` finds that string only in the matcher and its comment (`rowAction.ts:64`, `:79`), so the re-read branches never run. Same pattern as WR-07.
**Fix:** Remove the branches and their tests, or record one decision with WR-07 that they are kept on purpose.

### WR-18: Leaving the Install tab during an Optional content change leaves a stale list, and the next switch removes the DLC just added

**File:** `src/frontend/screens/Game/GamePage/components/InstallTab/OptInDlcRows.tsx:104-125`, `:195-203`
**Issue:** `info` is read when the component mounts and after a change this mounted instance made. Its effect depends on `[appName, applies]` only. If the component remounts while a change is queued or running, it reads the old installed set, has no `pending`, and never reads again when the update finishes.

Steps, on a bridge install with two optional DLC:
1. Turn A on.
2. While it is queued or downloading, switch tab (or open Downloads) and come back.
3. A reads off, and still reads off after the download finishes.
4. Turn B on. `desired` is `[B]`.
5. The plan treats the chosen list as the whole set and retires A's depots (`plan.rs:878-900`), deleting the files just downloaded.

The reverse also happens: a DLC being removed reads on, and the next change downloads it again.

The files can be downloaded again, so this is not classed as critical. Confirmed by reading the component and the planner. That a read during the download (not only while queued) still answers the old set is inferred from the install record changing when the update commits.
**Fix:** In `change`, re-read with `getSteamOptInDlc` immediately before dispatch and build `desired` from that answer (refuse the change if it is `null`). Also re-read whenever `gameBusy` goes from true to false, whether or not this instance started the change. The first also closes IN-12.

### WR-19: A GOG saves folder picked by hand after a failed lookup is stored without a name and later replaced by the default

**File:** `src/frontend/screens/Settings/sections/SyncSaves/gog.tsx:58`, `:68`, `:77`; `src-tauri/crates/gamelib-gog/src/saves/save_path.rs:570-572`
**Issue:** When the lookup fails and nothing is saved, the page writes `[{ name: '', location: '' }]` so there is a field to fill. A folder picked there is saved with an empty name. The next time the tab opens with GOG reachable, it sends that list to the lookup, which keeps an already-defined folder only when the name matches. `''` matches none, so the answer is the default locations and `gog.tsx:68` writes them over the user's choice without a word. The next sync then uses a different folder.

Steps: GOG game, no saved folder, offline → open ⚙ → Cloud Saves Sync → pick a folder → close → go online → open the tab again.

Older than this round (a failed request used to answer `[]` and produce the same blank), but the new `catch` keeps it, and the comment "Never write over a folder that is set" does not cover it. Meanwhile any sync sends `--name ""` to gogdl; I did not check what gogdl does with that.

The overwrite is confirmed by reading the full path.
**Fix:** Do not persist a nameless entry. Show the lookup failure with Retry, or keep the blank field in local state and carry a hand-picked folder over to the real location name once a lookup answers.

### WR-20: The settings dialog's Sync button runs while the game is running or being moved, and forced syncs there ask nothing

**File:** `src/frontend/screens/Settings/sections/SyncSaves/gog.tsx:87-98`, `:200-202`; `src/frontend/screens/Settings/sections/SyncSaves/legendary.tsx:84-94`, `:179`
**Issue:** Both buttons are disabled only for their own sync or a missing folder. Neither reads the game's status, and Force download and Force upload go straight through, although the same two commands confirm on the Install tab (T-100-14). The dialog opens at any time, from the game page or a card's menu.

Steps: start the game → open its settings → Cloud Saves Sync → Force download → Sync. Local saves are replaced under the running game.

Older than this round; these lines did not change. It needs a deliberate choice in a settings page, which is why it is a warning. Confirmed: no check in either section or in the backend (see CR-04).
**Fix:** Pass the same conflicting-action gate into both sections and confirm the two forced directions, or enforce "no sync while running or moving" once in the backend so every caller is covered.

## Info

### IN-12: `desired` is computed from the `info` snapshot taken at mount, and the update treats it as the complete set to keep

**File:** `src/frontend/screens/Game/GamePage/components/InstallTab/OptInDlcRows.tsx:195-203`
**Issue:** Still true. Unchecked DLC now use their wanted state, but every other entry still comes from the last read. WR-18 is a way to reach it that needs no second writer.
**Fix:** Re-read immediately before dispatch.

### IN-14: The saves-folder lookup runs ungated from "Open saves folder" and the Auto-sync switch

**File:** `src/frontend/screens/Game/GamePage/actions/installActionGates.ts:164`; `src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx:117-139`
**Issue:** Unchanged. Both can verify the Wine prefix and run legendary while the game is playing, moving or uninstalling. A judgement item: I did not trace what prefix verification does to a running game.
**Fix:** When no folder is saved, disable both under the same `conflicting(...)` rule as `syncNow`.

### IN-15: Auto-sync is saved as on before the folder lookup finishes

**File:** `src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx:117-130`
**Issue:** Unchanged. Play or quit during the lookup leaves auto-sync on with no folder. The effect is small.
**Fix:** Show the requested position from local pending state and persist only after a folder is found.

### IN-16: A slow lookup can overwrite a saves folder the user chose while it ran

**File:** `src/frontend/screens/Game/GamePage/actions/cloudSync.ts:168-192`
**Issue:** Unchanged. `lookUp` captures the settings before awaiting and writes the default with no check that the folder is still empty.
**Fix:** After the await, re-read the game's settings and persist only if the folder is still empty.

### IN-17: Already-defended-elsewhere — `executeCloudSync` still looks up missing folders

**File:** `src/frontend/screens/Game/GamePage/actions/cloudSync.ts:240-265`
**Category:** necessity
**Issue:** Unchanged. The one production caller passes the folder `ensure()` found, so the two fallback `getDefaultSavePath` calls duplicate `resolveCloudSavePaths`. Info because I did not prove no other runner can have `cloud_save_enabled`.
**Fix:** Remove the fallbacks.

### IN-18: A rejected sync leaves the settings page's button stuck on "Syncing"

**File:** `src/frontend/screens/Settings/sections/SyncSaves/gog.tsx:87-98`; `src/frontend/screens/Settings/sections/SyncSaves/legendary.tsx:84-94`
**Issue:** Neither handler has a `catch` or `finally`. A rejection (for example `legendary_sync_saves:failed`) skips `setIsSyncing(false)`, shows nothing, and is an unhandled rejection. Closing the dialog recovers. Older than this round.
**Fix:**
```ts
try {
  // existing await
} catch (error) {
  reportRowActionFailure({ action: 'syncSaves', appName, error })
} finally {
  setIsSyncing(false)
}
```

---

_Reviewed: 2026-12-29_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
