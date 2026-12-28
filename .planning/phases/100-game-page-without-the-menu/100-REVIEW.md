---
phase: 100-game-page-without-the-menu
reviewed: 2026-12-28T00:00:00Z
depth: standard
files_reviewed: 16
files_reviewed_list:
  - src-tauri/src/dialogs.rs
  - src-tauri/crates/gamelib-shortcuts/src/remove.rs
  - src-tauri/Info.plist
  - src/frontend/screens/Game/GamePage/index.tsx
  - src/frontend/screens/Game/GamePage/index.css
  - src/frontend/screens/Game/GamePage/actions/cloudSync.ts
  - src/frontend/screens/Game/GamePage/actions/rowAction.ts
  - src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts
  - src/frontend/screens/Game/GamePage/actions/useInstallLocationActions.ts
  - src/frontend/screens/Game/GamePage/actions/useSteamShortcut.ts
  - src/frontend/screens/Game/GamePage/components/CloudSavesSync.tsx
  - src/frontend/screens/Game/GamePage/components/RunsForMeToggle.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/LocationRow.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/SwitchRow.tsx
  - src/frontend/screens/Game/GamePage/components/LeftCard/index.css
findings:
  critical: 1
  warning: 6
  info: 4
  total: 11
  necessity: 2
status: issues_found
---

# Phase 100: Code Review Report

**Reviewed:** 2026-12-28
**Depth:** standard
**Files Reviewed:** 16
**Status:** issues_found

Round 4, focused on changes since 84d24e8d71. The round-3 report stays available in git.

## Summary

The defects are in the frontend, mostly in the on-demand saves-folder lookup (G-100-8) and the sync and switch failure states around it. No finding in the changed parts of `dialogs.rs`, `remove.rs`, `Info.plist`, the two CSS files, `index.tsx`, `LocationRow.tsx` or `SwitchRow.tsx`. For the large files (`dialogs.rs`, `index.tsx`) I read the changed regions and their surroundings, not every line. I ran no tests or builds.

CR-03 and WR-15 are older than diff_base. They are reported because they sit in listed files next to code this round changed.

**Round-3 findings (WR-09, WR-10, WR-11, IN-12, IN-13):** their files (`OptInDlcRows.tsx`, `installTabRows.test.tsx`) are outside this round's scope, so they are neither restated nor declared fixed. A search shows `OptInDlcRows.tsx` still uses no `gates`, `useRowAction` or `reportRowActionFailure`, so do not read their absence here as closure of WR-09 or WR-11. Older open ledger rows (for example WR-07) are not restated either.

## Critical Issues

### CR-03: Retry on a failed save sync ignores the sync gate, so a sync can run while the game is running or being moved

**File:** `src/frontend/screens/Game/GamePage/components/CloudSavesSync.tsx:187-198`
**Issue:** `Sync now` is disabled through `gates.syncNow`, which is `conflicting(...)`: any long action, or the game running. The "Syncing saves failed" branch passes no `retryDisabled`, so its Retry link stays live. The `noFolder` branch just above does pass it.

Sequence: a sync rejects, the failure row stays, the user presses Play (or Move), then presses Retry. A download or upload (`--skip-upload` / `--skip-download`) then runs against save files the game is using, or an install that is being moved. That risks overwriting local or cloud saves. The two force commands still ask for confirmation; the other two run at once.

The precondition is a rejected sync, which is less common than a failed one (a legendary run error resolves normally). This breaks D-11.
**Fix:**
```tsx
: syncRow.phase === 'failed'
  ? {
      message: ...,
      retryLabel,
      onRetry: () => { if (lastSync) void handleSync(lastSync) },
      retryDisabled: gates.syncNow.disabled,
      retryDisabledReason: reasonFor(gates.syncNow)
    }
```
Add a test: sync rejects, `is.playing` becomes true, Retry is `aria-disabled` and calls nothing.

## Warnings

### WR-12: "Open saves folder" turns the sync failure's Retry into a button that does nothing

**File:** `src/frontend/screens/Game/GamePage/components/CloudSavesSync.tsx:150-151,170,193-196`
**Issue:** One state, `lastAttempt`, records both sync attempts and folder opens. After a sync fails, clicking `Open saves folder` sets it to `'open'`. `syncRow.phase` is still `'failed'`, so "Syncing saves failed" and Retry stay on screen, but `retriesSync` is now false and `onRetry` returns without doing anything. Opening the folder to check the saves after a failed sync is a likely next step.
**Fix:** Keep the last sync direction in its own state (`lastSync`), set only by `runSync`, and use it for the sync-failure Retry. Keep `lastAttempt` for the `noFolder` branch only.

### WR-13: "Open saves folder" shows nothing while it looks the folder up, and each extra click opens the folder again

**File:** `src/frontend/screens/Game/GamePage/components/CloudSavesSync.tsx:150-160,230-245`
**Issue:** `handleOpenFolder` now awaits `paths.ensure()`, which for Legendary may verify the Wine prefix and runs legendary over the network. The `FactAction` gets no `busy` or `busyLabel`, so the button looks idle for the whole lookup. Further clicks join the same in-flight promise, and each one then calls `window.api.openFolder` when it resolves, so n clicks open the folder n times (for GOG, n times per location). This is the "row looks idle" problem G-100-20 fixed for Move.
**Fix:**
```tsx
const openRow = useRowAction('openSavesFolder', gameInfo.app_name)
// onClick: () => openRow.run(async () => { const found = await paths.ensure(); ... })
<FactAction busy={openRow.phase === 'busy'} busyLabel={findingLabel} ... />
```

### WR-14: A lookup that errors is recorded as "no saves folder", which can lock Auto-sync on and make its Retry switch it off

**File:** `src/frontend/screens/Game/GamePage/actions/cloudSync.ts:147-159`; `src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx:114-128,218-238`
**Issue:** When `resolveCloudSavePaths` rejects (offline, prefix could not be made, run failed), `found` stays `null` and `useNoFolder` is set exactly as for an empty answer. Consequences:
- All three controls say GameLib could not find the folder and ask the user to set one by hand, although the lookup never completed.
- The Auto-sync switch is `disabled={autoSyncNeedsFolder}` whether it is on or off. If it is already on with no saved folder (the GOG settings toggle allows this, as does a folder cleared later) and a `Sync now` lookup fails, it shows on and cannot be switched off from this tab. The Legendary settings toggle is also disabled with an empty path.
- In that state, if this row's earlier lookup had set `autoSyncNotFound`, its Retry calls `toggleAutoSync`, which sees the setting on and turns it off instead of retrying the lookup.

Also, `runSync` throws when nothing is found, leaving `syncRow` failed. Once the user sets a folder, the row reads "Syncing saves failed" although no sync ran.
**Fix:** In the `catch`, return `null` without touching `useNoFolder`, and give the Auto-sync row its own "lookup failed" message for that case. Use `disabled={autoSyncNeedsFolder && !autoSyncSaves}` so it can always be switched off, and have its Retry call an "enable" function, not the toggle.

### WR-15: Removing the Steam shortcut shows success even when the backend could not remove it

**File:** `src/frontend/screens/Game/GamePage/actions/useSteamShortcut.ts:65-68`; `src-tauri/src/shortcuts_native.rs:294-308`; `src-tauri/crates/gamelib-shortcuts/src/steam/mod.rs:458-535`
**Issue:** `removeFromSteam` answers `null` in every outcome. `steam_remove` records failed writes, corrupt files and refused entries, raises a "could not be removed" notification, and returns nothing. The hook then runs `setAddedToSteam(false)` unconditionally. The switch reads off while the entry is still in Steam, with no inline failure and no Retry, and the next click runs an add. This contradicts D-18 and the hook's own header ("`addedToSteam` itself is set only from the backend's answer").
**Fix:** Have `steam_remove` return whether every proven entry was removed, pass that through `remove_from_steam_with`, and fail the row on `false`:
```ts
const removed = await window.api.removeFromSteam(appName, runner)
if (removed) setAddedToSteam(false)
else { reportRowActionFailure({ ... }); setSteamFailed(true) }
```
A re-read with `isAddedToSteam` alone is not enough, because it also answers `false` for an unreadable file.

### WR-16: Switching tabs drops every row's pending state, so an action still running can be started again

**File:** `src/frontend/components/UI/TabPanel/index.tsx:19` (effect on `IntegrationRows.tsx:47-60`, `useSteamShortcut.ts:30-33`, `CloudSavesSync.tsx:48`, `RunsForMeToggle.tsx:37-39`)
**Issue:** `TabPanel` renders its children only while active, so leaving the Install tab unmounts `InstallTab`. All in-flight state is component-local: the D-24 pending positions, `steamRefresh`, `shortcutsBusy`, `autoSyncBusy` and the `useRowAction` phases. On return during a slow call, the switch shows the old position and is not inert, so a second add or remove can be sent. `Sync now` is also live during a manual sync, because the `syncSaves` handler sends no `syncing-saves` status. A failure that arrives while the tab is away is never shown. I did not check whether the runner layer refuses a second identical sync.
**Fix:** Hold pending and failed state per `appName` and action in a store (as `useNoFolder` already does), or keep `InstallTab` mounted and hide it.

### WR-17: Impossible-state guard — the three switches add invoke-timeout branches that cannot run

**File:** `src/frontend/screens/Game/GamePage/actions/shortcutsToggle.ts:81-84,121-146`; `src/frontend/screens/Game/GamePage/actions/useSteamShortcut.ts:84-87,102-116`; `src/frontend/screens/Game/GamePage/components/RunsForMeToggle.tsx:66`
**Category:** necessity
**Issue:** `isInvokeTimeout` matches `sidecar invoke timed out`. No Rust or TypeScript source produces that string; the only occurrences are the matcher and its comment, and `rowAction.ts:66-68` says so. `rereadShortcuts`, `rereadAddedToSteam` and the `stillRunning` argument therefore never run. This extends the pattern WR-07 (still open in the ledger) reported for Move. The comment calls it cover for a bound that might be added back.
**Fix:** Remove the three branches and their tests, or record one decision with WR-07 that the redundancy is intentional.

## Info

### IN-14: The saves-folder lookup runs ungated from "Open saves folder" and the Auto-sync switch

**File:** `src/frontend/screens/Game/GamePage/actions/installActionGates.ts:161`; `src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx:114-128`
**Issue:** `openSaves` is `unaffected(...)` and the Auto-sync switch takes no gate, which was harmless when they only opened a folder or wrote a setting. Both can now verify the Wine prefix and run legendary while the game is playing, moving or uninstalling. This is a judgement item: I did not trace what prefix verification does to a running game.
**Fix:** When no folder is saved (a lookup will run), disable both under the same `conflicting(...)` rule as `syncNow`.

### IN-15: Auto-sync is saved as on before the folder lookup finishes

**File:** `src/frontend/screens/Game/GamePage/components/InstallTab/IntegrationRows.tsx:119-126`
**Issue:** `setAutoSyncSaves(true)` persists first and is reverted only if the lookup later finds nothing. Play during the lookup, or quitting GameLib during it, leaves auto-sync on with no folder, contrary to the header comment "so launch never auto-syncs an empty folder list". The effect I traced is small (an empty Legendary path is logged and skipped).
**Fix:** Show the requested position from local pending state, as the other switches do, and persist only after `ensure()` returns a folder.

### IN-16: A slow lookup can overwrite a saves folder the user chose while it ran

**File:** `src/frontend/screens/Game/GamePage/actions/cloudSync.ts:146-163`
**Issue:** `lookUp` captures `savesPath` and `gogSaves` before awaiting, then writes the default with no check that the folder is still empty. If the user sets one in the settings dialog meanwhile, the default replaces it. This needs the user to act during the lookup.
**Fix:** After the await, re-read the game's settings and persist only if the folder is still empty.

### IN-17: Already-defended-elsewhere — `executeCloudSync` still looks up missing folders

**File:** `src/frontend/screens/Game/GamePage/actions/cloudSync.ts:210-232`
**Category:** necessity
**Issue:** The only production caller, `CloudSavesSync.runSync`, now passes the result of `ensure()`, which for Legendary and GOG is either a non-empty folder or `null` (and then throws before the call). The two fallback `getDefaultSavePath` calls duplicate `resolveCloudSavePaths`. Info because another runner with `cloud_save_enabled` would still reach the Legendary fallback, and I did not prove none can.
**Fix:** Remove the fallbacks, or route them through `resolveCloudSavePaths`.

---

_Reviewed: 2026-12-28_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
