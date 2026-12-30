---
phase: quick-261230-l5r
reviewed: 2026-12-30T03:51:42Z
depth: deep
diff: 99cbb28918..3913ad5cc9
files_reviewed: 17
files_reviewed_list:
  - src-tauri/src/steam_bridge_native.rs
  - src-tauri/src/steamlaunch_dispatch.rs
  - src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs
  - src-tauri/crates/gamelib-steambridge/src/session/adopt.rs
  - src-tauri/crates/gamelib-steambridge/src/session/ops.rs
  - src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs
  - src-tauri/crates/gamelib-steaminstall/src/uninstall.rs
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs
  - src-tauri/crates/gamelib-steaminstall/src/ops.rs
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src/frontend/screens/Game/GamePage/actions/steamInstalls.ts
  - src/frontend/screens/Game/GamePage/actions/useSteamInstalls.ts
  - src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts
  - src/frontend/screens/Game/GamePage/actions/installActionGates.ts
  - src/frontend/screens/Game/GamePage/components/InstallTab/SteamInstallsConfirm.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/DangerZone.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/index.tsx
findings:
  critical: 0
  warning: 5
  info: 0
  total: 5
  necessity: 0
status: issues_found
---

# Quick 261230-l5r: Code Review Report

**Depth:** deep. **Status:** issues_found (0 blockers, 5 warnings).

## Summary

No blocker. I found no path on which the sweep deletes an install the box did not list, deletes a different game's folder, or blocks
itself. The defects are in what the user is told, and in the state left behind when a removal is only partly done.

The findings come from reading the code and its callers and callees. No test was run and nothing was reproduced in the app.

## Narrative Findings (AI reviewer)

## Warnings

### WR-01: A bottle that could not be deleted is reported nowhere the user can see, and cannot be retried

**Classification:** WARNING
**File:** `src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs:356-362`,
`src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts:94-99`,
`src/frontend/screens/Game/GamePage/components/InstallTab/index.tsx:107`
**Issue:** The box says "The whole bottle GameLibSteamBridge-N is deleted too". When the engine refuses or fails that step, the entry
counts `refused` and the only signal is the row's failure line. That line lives in `DangerZone`, which is mounted only while
`gameInfo.is_installed`.

Scenario: a game has a native and a bridge install, Steam is closed, and "Delete Steam games directly in GameLib" is on. The bridge files
go, the bottle delete fails, then the native install goes. The native observation sees no manifest left, clears the entry and says "Game
Uninstalled". The danger zone unmounts, so the failure line never shows. The bottle, with its saves, is still on disk, and the user has
been told that everything went.

If another install survives, the line does show, but Retry cannot help. The list is built from manifests and the bridge manifest is gone,
so the bottle is in no later list.

The tests miss this because `installTabRows.test.tsx` keeps the game installed in every `refused` case.
**Fix:** Have the sweep say that the bottle stayed, for example `bottleLeft: true` in its tally, and have the shell push a request notice
that names it, as it does for the other refusals. For Retry, offer the leftover own bottle again, or say in the notice where it is.

### WR-02: The forced-Windows flag is kept when the bridge install went but its bottle stayed

**Classification:** WARNING
**File:** `src-tauri/src/steam_bridge_native.rs:454,480-482` (with `remove_all.rs:222-226`)
**Issue:** `swept_removed = swept.removed > 0`, but a `BottleLeft` outcome counts as `refused` although the install's files and manifest are
gone. With `nativeFollows` the sweep makes no closing observation, and the native observation does not clear the flag, since
`uninstall_absent` clears it only for a `bottle` or `bridge` source. So `forcedWindowsViaBottle` stays `true` with no Windows install left.

Scenario: a Mac game that also has the Windows build, installed through the bridge by choice (this sets the flag). The bottle delete fails,
and the native leg is refused, or is handed to Steam and cancelled there. The Mac install survives. `is_bottle_eligible` is still true, so
the game routes as a Windows game. If the `GameLibSteam` bottle was never set up, the ordinary Uninstall answers `BottleSetupRequired`
(`route.rs:1300`) and asks for bottle setup instead of uninstalling the Mac install. If the native install does go, the next install of the
game takes the Windows route (`route.rs:1130`).

The old sweep never cleared this flag, so this is a gap in the new clearing step, not a regression.
**Fix:** Report which installs' files went separately from `removed`, and forget the flag on that. The `bottleLeft` member from WR-01 is
enough: `swept_removed = swept.removed > 0 || swept.bottle_left`. Add a shell test for a tally with `removed: 0` and a bottle left. The
existing `a_sweep_that_removed_nothing_keeps_the_forced_windows_flag` covers only a real "nothing went".

### WR-03: A confirmed install that is unreadable or updating is treated as gone, so a partial removal reads as a full one

**Classification:** WARNING
**File:** `src-tauri/src/steam_bridge_native.rs:383-407`, `src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs:232-242`
**Issue:** `steam_installs` leaves out an entry whose shared-folder question fails, and `enumerate_copies` leaves out one that reads
`Unknown` or `Downloading`. The shell then reads "not in the list" as "gone" (`None => {}`) and counts it neither way. The plan's own table
says that something listed and still on disk counts as `refused`.

Scenario: the box lists native and bridge. Before the user presses Yes, Steam starts an update of the native install and its manifest loses
the "fully installed" bit, so it reads `Downloading`. The shell drops native and removes the bridge install with `nativeFollows: false`. The
closing observation does not count a `Downloading` install as a survivor, so it clears the library entry and says "Game Uninstalled". The
answer is `{ removed: 1, refused: 0 }`: no failure line, while the native install the user asked to remove is still there.

The same gap narrows the running check. It gets `now`, so an install that was left out is not looked under. A `GameLibSteam` copy started
from that bottle's own Steam, whose entry was left out, does not stop the removal of the other installs.

`a_gone_entry_counts_neither_way_and_a_new_one_is_in_no_leg` fixes the present behaviour without telling "gone" from "not readable".
**Fix:** For each confirmed entry missing from `now`, read that source's state (`steampoll_acf_read_state`). Count it neither way only when
it is `absent`; count it `refused` for anything else. `copy_confirmed_gone` in `acf_state.rs` is stricter still, because `absent` also covers
a manifest that does not parse and a library on an unplugged drive. Give the running check the folders of `now` plus the confirmed ones.

### WR-04: The box says a shared native folder stays, also when Steam does the removal

**Classification:** WARNING
**File:** `src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs:276`,
`src/frontend/screens/Game/GamePage/components/InstallTab/SteamInstallsConfirm.tsx:52-59`
**Issue:** `folderShared` describes what GameLib's own remover does: it deletes the manifest only and leaves the folder. The native install
goes to that remover only when Steam cannot do it, or when GameLib removes an install that Steam never adopted. In every other case Steam
uninstalls it, through `steam://uninstall` or `UninstallApp`. The box still says "Another game uses this folder, so the folder stays. Only
Steam's record of this game is removed."

Scenario: two games of one library share a folder, and the user removes all installs of one of them while Steam runs. The box promises that
only a record goes, but Steam deletes that game's own files. The box names less than is deleted, which decision 1 rules out. With the
setting off, the same entry also says "Steam asks you to confirm this one."

That Steam removes the files is general knowledge of Steam, not something this repo shows. That GameLib hands the removal over is in the code.
**Fix:** Show that sentence only for `bottle` and `bridge` entries. For `native`, use wording that is true for both removers, such as
"Another game uses this folder too. This game's own files in it may be deleted."

### WR-05: The native leg does not check that the install is still where the box said

**Classification:** WARNING
**File:** `src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs:375-394`,
`src-tauri/crates/gamelib-steaminstall/src/uninstall.rs:130-145,272-287`
**Issue:** The bottle leg compares the listed path twice, on the enumeration and on the state read. The native leg gets no path:
`native_copy_path` takes whatever the native manifest says at that moment. The shell compared it once, before the bottle leg. Deleting a
large install and its bottle takes seconds to minutes, so the "milliseconds" accepted under T-l5r-09 does not hold for this leg.

Scenario: the box lists the native install in library A. While GameLib deletes a large bridge bottle, Steam finishes moving the game to
library B. The native leg then deletes the folder in B, which the box never named. It is the same game's install, so no other game is at
risk, and the window is narrow.
**Fix:** Pass the confirmed path as an expectation only, for example `expectedPath` beside `nativeCopy`, and refuse in `uninstall_native`
when the manifest's path differs. Or build the list again just before the native leg and require the same `SteamInstall`.

## Checked, no defect found

- **Self-refusal and deadlock.** The `GamesInFlight` claim is not read by the sweep op or the native terminals. The sweep's uninstall flight
  is released before the native leg. Registrants are counted, not exclusive.
- **Wrong path.** With `nativeCopy` the path comes from the native manifest in every mode, and the native-library check still runs.
- **False "not running".** For the installs it is given, any failed read, listing or missing context ends as "cannot tell". The gap is only
  which installs it is given (WR-03).
- **Hand-over.** `handedOffToSteam` survives the reply narrowing, so a hand-over is not counted as a removal.
- **Library entry.** The settle pass moves a stale bridge path to the native install.
- **Renderer lists.** The game page is keyed by game, so an answer for one game cannot blank another's list.

## Tests and deltas.json

- `deltas.json` is honest. The replay derives the applied rules from each recording and requires them to equal the named ones. The recorded
  cases are unchanged.
- `ProdShell::running`, which combines the two running checks, has no test. Its parts are tested, and the shell tests script the final
  answer. The combination reads correctly.

## Not settled

- Whether Steam's manifest really loses the "fully installed" bit while an installed game updates. WR-03 stands without it for a failed
  shared-folder question or an unreadable manifest, but this decides how often it happens.
- How often a bottle delete fails in practice, for example with a Wine server still ending. This decides how often WR-01 and WR-02 show.
- Known and planned, so not counted: Retry on a list that cannot be read clears a true failure line, because the renderer cannot tell
  "unreadable" from "empty". It is in the SUMMARY's known limits.

---

_Reviewed: 2026-12-30T03:51:42Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: deep_

## Outcome

All five warnings (WR-01 to WR-05) were fixed in `26527b86f6`.
