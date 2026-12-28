---
phase: quick-261228-ue7
reviewed: 2026-12-29T00:00:00Z
depth: deep
files_reviewed: 35
files_reviewed_list:
  - public/locales/en/translation.json
  - src-tauri/Cargo.lock
  - src-tauri/crates/gamelib-app/src/mac32.rs
  - src-tauri/crates/gamelib-app/src/uninstall.rs
  - src-tauri/crates/gamelib-app/src/uninstall/steam.rs
  - src-tauri/crates/gamelib-downloads/src/actor.rs
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs
  - src-tauri/crates/gamelib-steaminstall/src/uninstall.rs
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs
  - src-tauri/crates/gamelib-steamlaunch/src/ops.rs
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs
  - src-tauri/crates/gamelib-steampoll/Cargo.toml
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
  - src-tauri/crates/gamelib-steampoll/src/dispatch.rs
  - src-tauri/crates/gamelib-steampoll/src/running.rs
  - src-tauri/crates/gamelib-steampoll/src/running_scan.rs
  - src-tauri/src/move_native.rs
  - src-tauri/src/steamlaunch_dispatch.rs
  - src-tauri/src/uninstall_native.rs
  - src/common/types/ipc/native.ts
  - src/common/types/ipc/nativeChannels.json
  - src/frontend/components/UI/UninstallModal/index.tsx
  - src/frontend/screens/Game/GamePage/actions/steamUninstallConfirm.ts
  - src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts
  - src/frontend/screens/Library/components/GameCard/index.tsx
  - src/frontend/screens/Settings/components/EnableSteamNativeDelete.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/DangerZone.tsx
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts
  - src-tauri/crates/gamelib-downloads/src/finished.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_install_route.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_adoption.rs
  - src-tauri/crates/gamelib-steampoll/tests/acf_copies.rs
  - src/frontend/screens/Library/components/GameCard/__tests__/uninstallFromCard.test.tsx
findings:
  critical: 0
  warning: 4
  info: 4
  total: 8
  necessity: 0
status: issues_found
---

# Quick task 261228-ue7: Code Review Report

**Depth:** deep
**Diff:** `91ecd506fc..97e4426aab -- src src-tauri public`
**Status:** issues_found

## Summary

No path was found that deletes a Steam game folder on Windows or Linux without `confirmed: true`, and the macOS
uninstall modes are unchanged apart from the extra running read when two games run. The route query and the uninstall
read the same `native_rule`, the retry repeats the manifest, path and shared-folder guards, and no case was found
where the history is written twice for one cancel.

Four warnings, all in what surrounds the delete: two come from the route query now being slow enough (up to 5 s) for
a user to act inside it, one is an existing history-row button that the new "cancelled" rows reach more often, and one
is the settings removal that runs when the uninstall has only been handed to Steam.

All findings were confirmed by reading the source. No test or cargo run was made. Not read in full: the new tests in
`gamelib-downloads`, `gamelib-steampoll` (`dispatch.rs`, `running_scan.rs`), `delegate_running_check.rs` and the other
frontend tests (names and assertions only, or not at all).

## Narrative Findings (AI reviewer)

## Warnings

### WR-01: A second click while the route query runs sends a second uninstall; the game page then says "Uninstall failed"

**File:** `src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts:45-56`,
`src/frontend/screens/Game/GamePage/components/InstallTab/DangerZone.tsx:47-48,72-75`,
`src/frontend/screens/Library/components/GameCard/index.tsx:372-392`

**Issue:** `uninstallNeedsConfirm` is awaited before anything marks the action as in progress. The row is busy only
once `uninstallRow.run` starts, and the card has no busy state. The query now starts `tasklist` or `pgrep` on Windows
and Linux (setting on), so the gap went from milliseconds to up to 5 s.

Scenario: Windows, setting on, Steam running. The user clicks Uninstall, sees nothing, clicks again. Both queries
answer `delegated` and both call `uninstall`. If the first call still holds the in-flight claim
(`uninstall_native.rs:575-577`), the second is rejected `BUSY`; `rowActionReducer` moves to `failed`, and the first
call's later `succeed` is ignored. The page shows "Uninstall failed. Details are in the log." with a Retry button
although Steam's window is up. If the first call has already finished, Steam is asked a second time and the uninstall
poll is started again. On the card, the second call is only logged, or Steam is asked twice.

**Fix:** Take a re-entry guard before the query, on both surfaces, and show busy during it on the page.
```ts
const asking = useRef(false)
async function startUninstall() {
  if (asking.current) return
  asking.current = true
  try {
    // existing body
  } finally {
    asking.current = false
  }
}
```

### WR-02: The box's Yes button works before the box knows that GameLib will delete

**File:** `src/frontend/components/UI/UninstallModal/index.tsx:68,92-96,143-152,335`

**Issue:** The box opens at once (`setShowUninstallModal(true)`, line 68) with `gamelibDelete = false`, so it reads
"Do you want to uninstall X?". It changes to "This deletes its files from your Steam library ..." only when its own
second `getSteamDeleteRoute` call returns. That call now runs the Steam process probe again. Yes is enabled the whole
time and sends `confirmed: true`.

Scenario: Windows, Steam closed, setting on. The user clicks Uninstall (first probe), the box appears, and a quick
Yes during the second probe deletes the folder although the deletion text was never shown.

**Fix:** Disable Yes until the route has answered for a Steam game (and clear the pending flag on every exit of
`checkIfIsNative`, including a failed `getGameInfo`), or pass the answer that `uninstallNeedsConfirm` already got into
the modal, which also saves the second probe.

### WR-03: Removing a "Canceled" history row also cancels a new download of the same game

**File:** `src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx:177-182`

**Issue:** For a finished, cancelled row the handler calls `handleClearItem` and then falls through to
`window.api.removeFromDMQueue(appName)`, because `current` and `confirmRemove` are both false. `Actor::remove` takes
the first queue entry with that name and, when it is in flight, cancels it.

The handler is not part of this diff, but the diff makes such rows appear in a new case (a download cancelled while
paused), and the removal now also writes history for the entry it takes out.

Scenario: the user pauses the download of X, cancels it (now listed as Canceled), queues X again, then clicks the
remove button on the old Canceled row to tidy the list. The new download of X is stopped.

**Fix:** A history row should only be cleared.
```ts
if (canceled && handleClearItem) {
  return handleClearItem(appName, params.runner)
}
```

### WR-04: A hand-over to Steam erases settings and the fix file even when the user then says No to Steam

**File:** `src-tauri/crates/gamelib-app/src/uninstall.rs:309,325-328`,
`src-tauri/crates/gamelib-steaminstall/src/uninstall.rs:215-233`

**Issue:** `delegate_to_steam` answers success as soon as the `steam://` URL is opened. The app layer treats that as
`RunEnd::Uninstalled` and runs `remove_settings_and_logs` (the box's "Erase settings" is on by default) and
`remove_fix_file`. The pattern is older than this change (setting off), but Windows and Linux users with the setting
on now reach it: the fix file on every hand-over, the settings on decision-table rows 2b and 8, where they accepted
GameLib's box and Steam's window follows.

Scenario: Steam starts between the query and the box's Yes (row 8). The user answers No in Steam's window. The game
stays installed; its GameLib settings, logs and downloaded fix file are gone.

**Fix:** Let the route reply say that the uninstall was only handed over, and skip the settings, log and fix-file
removal in that case (or run them when the uninstall poll sees the manifest go).

## Info

### IN-01: The new help text is not true for an install Steam never adopted

**File:** `src/frontend/screens/Settings/components/EnableSteamNativeDelete.tsx:41-44`,
`public/locales/en/translation.json:535`

**Issue:** It says that while Steam runs, Steam's window opens instead, and that with the setting off Steam's window
"always" opens. Decision-table rows 2 and 5 delete in GameLib, while Steam runs and with the setting off, for a
never-adopted install. The box shown there is the generic one (route `neither`).

**Fix:** Drop "always" and add a short exception for a game GameLib installed that Steam has not picked up yet.

### IN-02: The retry does not repeat the running-game check or the Steam-closed rule

**File:** `src-tauri/crates/gamelib-steampoll/src/acf_copies.rs:497-513`

**Issue:** Only the guards inside `remove_copy_pass` run again. The running check (`decide_native_delete`) and
`native_rule` sit above it. Between them and the second removal lie the first removal, the leftover walk (up to
100,000 entries) and the 1 s wait. A game or Steam started in that time does not stop the second try. This matches
CONTEXT ("the whole of `remove_copy` with its guards"), and the first pass has already begun deleting, so the added
exposure is small.

**Fix:** Either record that "all guards" means those of `remove_copy`, or pass a "still not running" closure in
`Removal` and ask it after the wait.

### IN-03: A library that disappears during the wait is reported as removed

**File:** `src-tauri/crates/gamelib-steampoll/src/acf_copies.rs:515-522`,
`src-tauri/crates/gamelib-steampoll/src/acf_state.rs:140`

**Issue:** `read_acf_state_located` drops steamapps folders that do not exist, so an unplugged or unmounted library
reads `Absent`, and `symlink_metadata` on the game folder reads `NotFound`. The second pass then answers `Removed`,
although the files are still on that drive. It needs a delete error followed by the drive vanishing within about a
second.

**Fix:** Also require that the steamapps folder the first pass used still exists before answering `removed_in_full`.

### IN-04: Two comments state things the code does not do

**File:** `src-tauri/crates/gamelib-steaminstall/src/delete.rs:299-301`,
`src-tauri/crates/gamelib-downloads/src/actor.rs:1081-1082`

**Issue:**
- "on Windows Steam decides after the hand-over or is closed": decision-table row 2 runs mode `gamelib` on Windows
  with Steam running and no hand-over. The Windows check there is the registry app id only.
- "unless it is superseded: then the cancel recorded it": when a title is cancelled and queued again before the run
  ends, the run is superseded after the cancel (the cancel saw a current run and recorded nothing). Neither writes the
  entry. The queued download records its own end later, under the same app and runner, so little is lost.

**Fix:** Correct both comments.

## Dispositions

| Finding | Status | Note |
| --- | --- | --- |
| WR-01 | fixed | A second click is ignored until the first one is over, on the game page and the library card |
| WR-02 | fixed | Yes is off until the box knows who deletes the files (Steam games only) |
| WR-03 | fixed | The button of a canceled history row only clears the row |
| WR-04 | deferred | Older than this change; todo `2026-12-28-steam-settings-erased-although-the-uninstall-was-cancelled-in-steam.md`, extended with the fix file |
| IN-01 | fixed | "always" is gone. The rare install that Steam has not picked up yet is not explained in the help text |
| IN-02 | skipped | accepted: CONTEXT asks for the guards of `remove_copy`; the first pass has already begun to delete |
| IN-03 | fixed | The steamapps folder must still be there for "both gone" to count as removed |
| IN-04 | fixed | Both comments corrected |

---

_Reviewer: Claude (gsd-code-reviewer)_
_Depth: deep_
