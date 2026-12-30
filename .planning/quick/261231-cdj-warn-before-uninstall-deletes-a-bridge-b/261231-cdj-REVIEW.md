---
phase: quick-261231-cdj
reviewed: 2026-12-30T20:56:56Z
depth: deep
diff_base: 9f2188119eb573fa7b6f8ed2157360d8b17d374b
files_reviewed: 25
files_reviewed_list:
  - src-tauri/crates/gamelib-steaminstall/src/bridge_contents.rs
  - src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs
  - src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs
  - src-tauri/crates/gamelib-steambridge/src/install/flow.rs
  - src-tauri/crates/gamelib-steambridge/src/install/test_fakes.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_uninstall.rs
  - src-tauri/crates/gamelib-steambridge/tests/golden_remove_all_copies.rs
  - src-tauri/crates/gamelib-steambridge/tests/install_log_hygiene.rs
  - src-tauri/crates/gamelib-steambridge/tests/maintenance_log_hygiene.rs
  - src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
  - src-tauri/crates/gamelib-app/src/uninstall.rs
  - src-tauri/crates/gamelib-app/src/uninstall/steam.rs
  - src-tauri/crates/gamelib-app/src/mac32.rs
  - src-tauri/src/uninstall_native.rs
  - src-tauri/src/steam_bridge_native.rs
  - src-tauri/src/steamlaunch_dispatch.rs
  - src-tauri/src/inprocess_args.rs
  - src/frontend/components/UI/BridgeBottleChoice/index.tsx
  - src/frontend/components/UI/UninstallModal/index.tsx
  - src/frontend/screens/Game/GamePage/actions/bridgeBottle.ts
  - src/frontend/screens/Game/GamePage/actions/steamInstalls.ts
  - src/frontend/screens/Game/GamePage/actions/steamUninstallConfirm.ts
  - src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts
  - src/frontend/screens/Game/GamePage/components/InstallTab/SteamInstallsConfirm.tsx
findings:
  critical: 1
  warning: 6
  info: 4
  total: 11
  necessity: 0
status: issues_found
---

# Quick 261231-cdj: Code Review Report

**Depth:** deep
**Status:** issues_found

## Summary

One location in a bottle still loses a whole game without a word (CR-01). "Keep the bottle" can report the game
uninstalled while its files are still there (WR-01), and can say "nothing was deleted" after files were deleted (WR-02).
Three texts mislead (WR-03 to WR-05), and one test comment claims a case that it does not run (WR-06).

The main guard holds. Every caller of `engine_bottle_remove_bridge` scans right before the call, and a report the user did
not see allows only a clean bottle.

**How it was checked.** By reading the diff, its callers and the removers it calls. CR-01 and the reads behind WR-01 were also
reproduced with a scratch program outside the repo, over a temp folder, that called the real `scan_bridge_bottle`,
`find_bridge_install_bottle` and `read_acf_state`. No test suite was run, and no real bottle was touched.

## Narrative Findings (AI reviewer)

## Critical Issues

### CR-01: A game folder directly in a bottle user's folder is not found, and the bottle is deleted without naming it

**File:** `src-tauri/crates/gamelib-steaminstall/src/bridge_contents.rs:534-548`, `:565-571`
**Classification:** BLOCKER
**Issue:** `users()` passes every folder of `users/<name>` to `program_folders()`, which looks only at the *child folders* of that
folder. An `.exe` that lies directly in the folder is never looked at.

**Scenario:** The user puts a game in `drive_c/users/crossover/MyGame/`, with `MyGame.exe` and `MyGame_Data/level0` (the usual Unity
layout). The scan answers `found: [], complete: true` (reproduced). The box names nothing, "Remove this game's bottle" is
preselected, and the last scan agrees. Yes deletes the game.

The code follows the plan's table literally ("a child folder of those that holds an `.exe`"). The SUMMARY's limits mention a loose
`Desktop/game.exe`, but not that a whole game folder one level up is missed. The same gap covers a loose `.exe` in
`AppData/Local/Programs`.

**Fix:** Name the folder itself when it holds an `.exe` directly:

```rust
fn program_folders(&mut self, dir: &Path, at: &[&OsStr]) {
    let entries = self.list(dir);
    if entries.iter().any(|(name, kind)| kind.is_file() && is_exe(name)) {
        self.report(at);
    }
    for (name, _) in entries.iter().filter(|(_, kind)| kind.is_dir()) {
        if self.holds_exe(&dir.join(name), EXE_DEPTH) {
            self.report(&[at, &[name.as_os_str()]].concat());
        }
    }
}
```

Add a test with `drive_c/users/x/MyGame/MyGame.exe`. If the gap is accepted instead, the SUMMARY's limits should say it.

## Warnings

### WR-01: With an unparsable manifest, "keep the bottle" reports the game uninstalled and leaves all its files

**File:** `src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs:371-372`
**Classification:** WARNING
**Issue:** `remove_only_the_game` takes the state `absent` as "there is no manifest". `read_acf_state` also answers `Absent` for a
manifest that exists but does not parse, cannot be read or is too large: `find_acf` drops the record
(`gamelib-steamfiles/src/library.rs:217`). The doc of `copy_confirmed_gone` (`acf_state.rs:171-174`) warns about exactly this.

**Scenario:** The bridge game's manifest is empty or damaged. `find_bridge_install_bottle` only checks that the file exists, so the
uninstall still takes the bridge route. The scan is incomplete, so **Keep is preselected**. On Yes the op answers
`{ outcome: "absent" }`, the observation runs, and the title reads uninstalled. The game's folder and the manifest are still on disk,
and no notice is shown. The reads were reproduced: route = the bottle, `complete: false`, state = `Absent`. The next install-state
pass also reads such a title as not installed, which limits how long the box can be reached.

The plan asks for the opposite: an unreadable manifest is "nothing observed, one word". A dead end in the same state logs "the game
is removed" when it was not (`flow.rs:746-749`).

**Fix:** Accept `absent` only when the manifest file is really gone:

```rust
Some("absent") => {
    let roots: PollRoots = serde_json::from_value(roots.clone()).map_err(|_| GameStays::Unverified)?;
    return if copy_confirmed_gone(&roots, app, AcfSource::Bridge, None) {
        Ok(GameGone::Absent)
    } else {
        Err(GameStays::Unverified)
    };
}
```

### WR-02: A removal that stopped part-way tells the user "nothing was deleted"

**File:** `src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs:387-391`, `:431-437`; `src-tauri/crates/gamelib-app/src/uninstall/steam.rs:35-38`
**Classification:** WARNING
**Issue:** The remover answers `refused` with `deleteFailed: true` when a delete errored and files may already be gone.
`remove_copy` ignores that member, so with the bottle kept it becomes `UNVERIFIED`, and then the notice
`uninstall-refused-unverified`: "GameLib couldn't confirm {{game}}'s install folder is safe to remove, so nothing was deleted."

**Scenario:** The user keeps the bottle, and one file in the game's folder cannot be deleted (a locked file, or a folder without write
permission). `remove_dir_all` has already deleted part of the game. The notice says that nothing was deleted, and the title still
reads installed. The bottled and native routes separate this case already (`gamelib-steaminstall/src/delete.rs:426-434`, where it is
`failed`, not `refused`).

**Fix:** Carry `deleteFailed` out of `remove_copy` as its own `GameStays` value and its own op word. In `steam.rs` leave that word out
of `KEPT_BOTTLE_REFUSALS`, so that it falls to `BridgeReply::Error` and shows `uninstall-failed` ("Some files may remain; try
uninstalling again.").

### WR-03: The refusal notice says that the bottle holds something new when the scan only did not finish

**File:** `src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs:219-225`; `public/locales/en/gamelib.json:1450`
**Classification:** WARNING
**Issue:** `allows_deleting` is false for two reasons: something new was found, or the scan is incomplete now and was complete in the
box. Both answer `contents-changed`, and the notice says "Its bottle holds something that was not in the list you confirmed."

**Scenario:** The box showed a clean bottle. At Yes the disk is busy and the scan passes its 2 seconds. Nothing is new, but the user is
told that something is, and looks for it. The next box may show a clean bottle again.

**Fix:** Give the incomplete case its own word and text, or use one text that is true for both, for example "{{game}} was not
uninstalled. GameLib found something new in its bottle or couldn't check all of it. Uninstall the game again to see what it found."

### WR-04: "Remove all Steam installs" advises deleting a bottle that it kept because of unseen content

**File:** `src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs:459-464`; `public/locales/en/gamelib.json:1435`
**Classification:** WARNING
**Issue:** When the second scan finds more than was shown, the entry becomes `BottleLeft`, the same as a deletion that failed. The
notice is "The CrossOver bottle {{bottle}} of {{game}} could not be deleted. You can delete it in CrossOver."

**Scenario:** While the game's files go, something new appears in the bottle, or the second scan does not finish. The bottle is kept
to protect it, but the notice says that the deletion failed and tells the user to delete it by hand. The user who follows it loses
the content that the check protected. By then the title reads uninstalled, so no GameLib box can name the content.

**Fix:** Answer a separate reason and say why: "The bottle {{bottle}} was kept, because it holds something that was not in the list you
confirmed. Look inside before you delete it in CrossOver."

### WR-05: The box sends users without CrossOver to CrossOver

**File:** `src/frontend/components/UI/BridgeBottleChoice/index.tsx:72-79`; `public/locales/en/gamelib.json:1541`
**Classification:** WARNING
**Issue:** `bottleStays` always says "You can delete the bottle in CrossOver." Bridge bottles are also made by the built-in engine
(`gamelib-engine/src/bottles/fallback_bottle.rs`), which is the fallback for a Mac without a usable CrossOver.

**Scenario:** A user without CrossOver keeps the bottle because the box suggests it. The advice cannot be followed, and GameLib has no
button to delete the bottle later. The space stays used, with no hint where the bottle is.

**Fix:** Name the place instead, which is true for both engines: "GameLib does not delete it later. It is in
~/Library/Application Support/CrossOver/Bottles."

### WR-06: A test names the "unreadable manifest" case but does not run it, and so hides WR-01

**File:** `src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs:887-903`
**Classification:** WARNING
**Issue:** The comment of `a_game_that_is_not_cleared_for_removal_stays_with_one_word` lists "an unreadable manifest". Its row
`("800035", "Hoard", "x", None)` writes a manifest that parses well and only has a non-numeric `StateFlags`. That reads as
`downloading`, not as unreadable. A manifest that does not parse answers `absent` and is reported as gone.

**Fix:** Add rows whose manifest is empty and `not a manifest {{{`, and expect `UNVERIFIED`, nothing observed and the files on disk. They
fail today and pass with the fix of WR-01.

## Info

### IN-01: A folder with the game's own name, added after the bottle was kept, is lost at a dead end

**File:** `src-tauri/crates/gamelib-steambridge/src/install/flow.rs:702-705`
**Issue:** The dead end scans after the download, when the new manifest already claims `common/<installdir>`. If the user moved a modded
copy to that name after the uninstall, the reinstall writes over it, the scan counts it as the game's own, and the CEG or win64 dead
end deletes the bottle with it. Keeping the bottle deletes that folder first, so it can only be there if the user put it there later.
**Fix:** Scan before the download too, and keep the bottle at a dead end when that first scan was not clean.

### IN-02: A half-finished update cannot be removed with the bottle kept, and the notice gives the wrong reason

**File:** `src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs:371-375`
**Issue:** An interrupted update leaves `StateFlags` 1026, which reads as `downloading`. Keep then always answers "couldn't confirm the
install folder is safe to remove". Deleting the whole bottle still works, so the user is not locked out, but the way to keep the
bottle (finish the update first) is not said.
**Fix:** A separate word for `downloading`, with a text that says to finish or cancel the update first.

### IN-03: "Remove all Steam installs" does not say why the bridge install was refused

**File:** `src-tauri/src/steam_bridge_native.rs:487-497`
**Issue:** A bottle that holds more than was shown only adds one to `refused`. The page shows "Couldn't remove every Steam install.
Details are in the log." The plain Uninstall has a notice for the same refusal. The other listed installs are still removed, so only
the bridge entry is refused, not the whole action.
**Fix:** Push `uninstall-refused-bottle-contents` here too, with a text that fits both boxes.

### IN-04: The sweep's second scan is never tested with a game that really goes

**File:** `src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs:457-459`
**Issue:** The comment says that an unchanged bottle still matches after the manifest is gone. The sweep tests use a bottle with no game and
no manifest and a scripted remover, so nothing proves it. By reading, the claim is right.
**Fix:** Run one sweep over `home_with_game` with `DiskPoll` and a report naming `Games`, and expect one engine call.

## Checked, no finding

- **Deleting without a scan:** the three callers of `REMOVE_BRIDGE_OP` all scan right before it. `provision::discard` removes only a
  bottle that this process created, and forgets it when a later install reuses it.
- **Renderer:** Yes is disabled until the route and the game facts are read (`uninstallFromCard.test.tsx:160-178`). The box is mounted
  per opening and per game, and "Remove all" asks for a fresh list before it opens. A failed, malformed or missing report reads as
  not checked on macOS. If a wrong report got through, the shell's own scan would still decide.
- **Comparison:** case, Unicode form, replaced characters and cut names were followed. Repeated names are counted, and a cut makes the
  report incomplete. A missing manifest adds findings and never hides any.
- **Links:** none is followed. A bottle, a `drive_c` or a manifest path that is a link makes the report incomplete.
- **Refusing for ever:** a folder that stays unreadable and a limit that is always hit are both shown as incomplete, and the deletion is
  then allowed when the user chooses it.
- **32-bit Mac reinstall:** the Steam offer does not go through `uninstall` (it uses `steam_clear`), so `bottle: None` there reaches only
  the other stores.
- **Accepted gap:** the few seconds between the last scan and the end of the deletion (T-cdj-12) are real and recorded.

---

_Reviewer: Claude (gsd-code-reviewer)_
_Depth: deep_
