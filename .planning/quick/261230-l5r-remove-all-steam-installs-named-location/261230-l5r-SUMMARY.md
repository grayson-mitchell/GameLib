---
phase: quick-261230-l5r
plan: 01
subsystem: steam
status: complete
tags: [steam, uninstall, macos, ipc, deletes-user-files]
provides:
  - "getSteamInstallCopies: the one list of a title's Steam installs (native, shared bottle, bridge bottle)"
  - "steamRemoveAllCopies(appName, copies): removes only listed installs that are unchanged, never while the game runs"
  - "The native copy removed by the Uninstall route's own rule, through Steam where possible"
key-files:
  created:
    - src/frontend/screens/Game/GamePage/actions/steamInstalls.ts
    - src/frontend/screens/Game/GamePage/actions/useSteamInstalls.ts
    - src/frontend/screens/Game/GamePage/components/InstallTab/SteamInstallsConfirm.tsx
    - src-tauri/crates/gamelib-steamlib/tests/forced_windows.rs
  modified:
    - src-tauri/src/steam_bridge_native.rs
    - src-tauri/src/steamlaunch_dispatch.rs
    - src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs
    - src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs
    - src-tauri/crates/gamelib-steaminstall/src/uninstall.rs
    - src-tauri/crates/gamelib-steaminstall/src/delete.rs
    - src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts
    - src/common/types/ipc/nativeChannels.json
decisions:
  - "Only an install equal, member for member, to a confirmed one is removed; a changed one counts as refused"
  - "A sweep that answers an error word leaves the native install in place"
  - "The sweep also refuses a bottle copy whose manifest now points at a path other than the listed one"
  - "A confirmed install that is missing and not shown to be gone stops the whole removal"
  - "A bridge bottle that stays is said in a notice that leaves only on dismiss or replacement"
  - "The native leg is told the confirmed path, as an expectation only, and refuses a manifest naming another"
estimate:
  tokens: 260000
  tasks: 3
actuals:
  tokens: 112369 # chars/4 over `git diff main...HEAD`, locale files included
  tasks: 3
  commits: 5 # first-parent: three tasks, the review fixes and the merge of main
commits: 5
plan_head_before: 99cbb289181b070d823f5cc4a77908a3ce3a9e04
plan_head_after: e80a0b1cdc879bf9e0f12606ece4a36e89bd8b20
---

# Quick 261230-l5r: Remove all Steam installs Summary

"Remove all copies" is now "Remove all Steam installs": shown only with more than one install, its box names each folder and bottle,
a running game refuses the whole removal, and the Steam library's copy goes the way Uninstall removes it.

Nothing was run against real games, bottles or Steam, and the app was not started. All tests use fakes and temp folders.

## Commits

| Task | Commit     | What                                                                  |
| ---- | ---------- | --------------------------------------------------------------------- |
| 1    | 1f8a71ca1f | List a title's Steam installs and name them before removal            |
| 2    | 3826daa5a0 | Native-copy removal and one running check for several installs        |
| 3    | 3913ad5cc9 | Remove only the named installs, never while the game runs; close todo |
| fix  | 26527b86f6 | The five warnings of `261230-l5r-REVIEW.md`                           |
| merge | e80a0b1cdc | `main` (fbe3a0a2c8) into this branch                                 |

## Review fixes (26527b86f6)

All five findings held up against the code. Tests were written first and seen to fail.

| Finding | Fix |
| ------- | --- |
| WR-01 | The sweep answers `bottleLeft: true` (still counted refused). The shell pushes `uninstall-bottle-left`, naming the bottle, after everything else. Alone it shows no failure line; with another refusal it shows both. |
| WR-02 | The forced-Windows flag is forgotten when an install's files went, also with its bottle left (`removed: 0` tested). |
| WR-03 | A confirmed install missing from the rebuilt list counts as gone only when its manifest reads absent. Otherwise nothing is removed and the answer is refused. The running check also gets confirmed folders that are not gone. |
| WR-04 | A shared native folder gets its own sentence; bottle and bridge keep the old one. |
| WR-05 | `expectedPath` travels with `nativeCopy`, required with it. Modes `gamelib`, `direct` and `delegate` refuse another path, and `gamelib` reads the manifest again after Steam could not remove, before its own delete. |

## Merge of main (e80a0b1cdc)

Conflicts: the channel inventory (now 258), `genI18nGateScope.test.ts` (scope 387, fork-touched 512), `ipcDomainCensus.test.ts`
(289), `i18nGateScope.json` (both notes kept), and two generated files, rebuilt with their generators. `gen-i18n-gate-scope` run
after the merge commit gave the merged file list (only its timestamp differed, so it was not committed). `.planning/STATE.md` is
main's.

**Does the native leg reach l01's leftover deletion? No**, so the box still names everything deleted and nothing was changed:

- The leg calls the `steamlaunch` route and `steaminstall` terminals. `remove_move_leftovers` has one caller,
  `gamelib_app::uninstall`, which the sweep never enters.
- That flow skips leftovers for Steam (`client_managed`).
- No Steam move record exists (`writes_move_records` covers Epic, GOG and Amazon only).

## Verification on the merged tree

All the plan's verify commands were run again.

| Check | Result |
| ----- | ------ |
| whole gamelib-shell test binary | 2292 passed, 0 failed, 2 ignored |
| steambridge `--lib` and golden/hygiene tests | 1336, 7, 6, 6, 4 passed |
| steaminstall | 81, 17, 4, 7, 3, 19 passed |
| steamlaunch | 180, 30, 5, 20, 8 passed |
| steambridge `session`, steamlib `--lib`, i18n, steampoll | passed |
| whole Meta jest project | 4766 passed, 0 failed, 29 skipped |
| whole Frontend jest project | 7890 of 7890 |
| `check:ipc-contract`, codecheck, lint (0 errors), find-deadcode, jest-mock-ceiling | passed |
| planning-gates | 12 of 12 |
| clippy (host and `x86_64-pc-windows-gnu`), `cargo fmt`, prettier | passed |
| fixtures diff without `deltas.json` | no change |

The only non-zero exit is Task 2's fixture diff, which predates Task 3 and now lists `deltas.json`, the intended change. Task 3's
form of the check excludes it and passes. Nothing else fails. A-17 passes since main's `e77a0f4db7`.

## Verification before the review (per task)

### Task 1

- steamlaunch `--lib`, `golden_install_route`, `bottled_no_widening`: 179, 17, 30 passed.
- gamelib-shell `steamlaunch_dispatch native_router`: 87 passed.
- gamelib-i18n, steampoll, steampoll-cli, steamlib: 0 failed (1 ignored).
- Frontend jest (5 files): 260 of 260; `versionChoice.test.tsx` 40 of 40.
- `check:ipc-contract` up to date; `lint-translations:gamelib` 0 hard failures; `i18n-churn-guard` clean; old-key greps 0.
- Meta jest (the 9 listed files): `genI18nGateScope` 25 passed, 1 failed (A-17, older than this task), 1 skipped; other 8 passed.
- codecheck, jest-mock-ceiling, lint (0 errors, 237 warnings), find-deadcode, prettier, clippy, `cargo fmt --check`: passed.

### Task 2

- steaminstall tests: 81, 14, 4, 7, 3, 19 passed. steamlaunch: 180, 30, 5, 20, 8 passed.
- steambridge `--lib session` 262 passed; steamlib `--lib` 43 passed; `forced_windows` 2 passed.
- clippy and `cargo fmt --check` passed after one lint and one format fix; `delegate_running_check` 14 passed.
- No recorded fixture changed.

### Task 3

| Check                                                         | Result                                        |
| ------------------------------------------------------------- | --------------------------------------------- |
| steambridge `--lib` and four golden or hygiene tests          | passed (1336 lib, 7, 6, 6, 4)                 |
| whole gamelib-shell test binary                               | 2263 passed, 0 failed, 2 ignored              |
| Frontend jest (5 files)                                       | 274 of 274                                    |
| `check:ipc-contract`                                          | up to date                                    |
| whole Meta jest project                                       | 4763 passed, 3 failed, 29 skipped (see below) |
| codecheck, lint (0 errors), find-deadcode, i18n-churn-guard   | passed                                        |
| planning-gates (after the commit)                             | 12 of 12                                      |
| prettier over the 8 listed files                              | passed                                        |
| clippy (host and `x86_64-pc-windows-gnu`), `cargo fmt`        | passed                                        |
| fixtures diff against the merge base (except the deltas file) | no change                                     |
| todo moved from `pending/` to `completed/`                    | yes                                           |

The three Meta failures at that time (none is left on the merged tree):

- `genI18nGateScope` A-17 ANTI-ROT: `ScriptsCard.tsx` (from 261229-txd) is missing from `meta/i18nForkTouchedFiles.json`. It was
  so at the base commit. Not fixed here.
- `downloadHelperBinaries` freshness: reads `public/bin/.release_tags`, a gitignored file this fresh worktree does not have.
- `helperIntegration` "full table evicts its oldest unauthenticated slot": failed once in the full run; the file passes 67 of 67
  alone, and passed in the earlier full run. This task does not touch the C helper.

`shimAbiGate` also failed in the first full run, passed alone and passed in the second full run.

## Deviations from Plan

1. **[Deletes less]** `steam_installs` leaves out an entry whose path is not `<steamapps>/common/<one folder>`, and names no bottle
   for a path holding `..`.
2. **[Deletes less]** The sweep's pre-check also refuses (`path-changed`) when the installed manifest's path differs from the
   listed one.
3. **[Rule 3] `meta/__tests__/genI18nGateScope.test.ts`** (Task 1; in a verify command, not in `files_modified`). Adding the three
   new files to `meta/i18nGateScope.json` moved three hardcoded counts in that test (507 to 510, 382 to 385, plus the dated note).
   Only the counts changed; no assertion was loosened.
4. **[Rule 3] `versionChoice.test.tsx`** (Task 1; not in the plan). `steamInstallCount` became a required input of
   `installActionGates`, so this test's call did not type-check. Added `steamInstallCount: 0`.
5. **`gamelib-steamlib/tests/forced_windows.rs`** (Task 2; new): the `--lib` tests have no store fixture.
6. **[Rule 1] `.planning/IPC-PORT-INVENTORY.md`** (Task 3 commit; not in the plan). `planning-gates` failed because
   `getSteamInstallCopies`, added in Task 1, was in no bucket line. Added a section and raised Unique channels 255 to 256.
7. **[Rule 3] `i18n-gate-exempt:` marker** on `NOTICED_ERRORS` in `steamInstalls.ts`. `hardcodedStringGate` read the shell's words
   `game running` and `running check failed` as UI text. The marker covers that one constant; the gate itself is unchanged.
8. The source enum is the existing `AcfSource`, not a new one.
9. `installs_open` answers "yes" for a live or starting session phase, or a running launch.
10. Commit messages end with `Claude Sonnet 5.6`, the model that did the work, not the `Claude Opus 5.6` named in the dispatch.
11. **[Deletes less]** WR-03: "gone" also needs the manifest file to be missing, and for the Steam library every listed folder to
    be there, because an unplugged drive or an unparsable manifest also reads `absent`.
12. The left-bottle notice stays until dismissed or replaced; the other request notices hide after 8 seconds.
13. `pnpm` installed dependencies and downloaded helper binaries inside the worktree by itself after the merge (gitignored files).

## Known limits

- `parseSteamInstalls` cannot tell an unreadable list from an empty one, so Retry on an unreadable list clears the failure line, as
  planned.
- `graphify update .` was not run in the worktree; it is owed in the main checkout after the merge.
- There is one request-notice slot, so a later notice takes the left-bottle notice's place. After a hand-over to Steam, "Steam
  didn't start the uninstall" can do that about two minutes later.
- A stale library folder in Steam's list makes a Mac install that vanished while the box was open read "not shown to be gone";
  the removal is refused once, and the next box no longer lists it.

## Known Stubs

None.

## Operator checks and notes

**Live checks for the operator (macOS).** None blocks the merge. Start the app with `pnpm tauri:dev`. Use a small game that can be installed
again and that has a Mac and a Windows version. Order matters: install the Windows one in GameLib first (arrow beside Install, "Install with
options…"), then the Mac one from Steam itself. The other way round does not work: once GameLib sees the Mac one, it offers no install.

**Results, 2026-12-30 (macOS, WazHack 264160, Windows version first, then Mac version from Steam).**
- 2 passed: the button showed with two installs (page speed not reported).
- 3 passed: the box listed both folders and the bottle correctly.
- 4 passed: the box listed only those two folders, and the Desktop copy was still there after step 7.
- 6 passed: started from Steam, the button stayed live, Yes gave the running notice, and the log says nothing was removed.
- 7 passed: both folders, Steam's manifest and the bottle `GameLibSteamBridge-264160` were gone on disk, the other GameLib bottles stayed,
  and Steam offered Install without a restart (log: UninstallApp accepted). The message count was not reported.
- 1, 5, 8, 9 and 10 passed in a second round the same evening (operator's report). For 8, the log says the Windows version was swept and
  the Mac one handed to `steam://uninstall`; afterwards the bottle was gone on disk and the Mac install still there. For 9, the ordinary
  Uninstall took the Windows version first, then the Mac one.
- 11 not run: two games sharing a Mac folder is hard to set up, and it changes one line of the box. No live check is owed.

1. Open a Steam game with one install, Install tab: there is no "Remove all Steam installs…". Uninstall is there.
2. Open the game with two installs: the button is there, and the page opened as fast as before.
3. Press it. The box shows both folders with their full paths, says that the bottle `GameLibSteamBridge-<number>` goes too, that mods go, and
   that copies kept elsewhere stay. Compare the paths with Finder. Press No: nothing changes.
4. Copy the Mac game's folder to the Desktop, as for a modded copy. The box does not list it. Do step 7 later and see that it is still there.
5. Start the Windows version from GameLib, leave it running, and look at the button: it is grey with "Quit the game first".
6. Start the Mac version from Steam itself, then press the button and Yes: a notice says that the game is running, and both installs are still
   there.
7. Quit the game. Setting "Delete Steam games directly in GameLib" on, Steam open: press the button and Yes. Both folders and the bottle are
   gone, Steam no longer lists the Mac version as installed without a restart, there is one "Game Uninstalled" message, and no message that a
   copy is still installed.
8. Install both again, turn the setting off, and open the box: the Mac line says that Steam asks. Press Yes: the Windows version and its bottle
   go, and Steam's own window asks about the Mac version. Press Cancel in Steam: GameLib shows the Mac install, no failure line, and Play
   starts the Mac version. The button is gone, because one install is left. After about two minutes GameLib may say that Steam did not start
   the uninstall; that is known.
9. With both installed, uninstall once with the ordinary Uninstall…: the message says that another copy is still installed and to uninstall
   the game again. Do that: the other one goes.
10. Leave the page open while an install of the second version finishes: the button appears without leaving the page.

**Added by the review fixes.**

11. With two games sharing a Mac folder, open the box: the Mac line says Steam may delete the files or leave the folder.
12. If a bottle ever survives a removal: a notice names it and stays until dismissed. No step provokes this on purpose.

**Notes for the SUMMARY.**
- The survivor notice does not name the button, because with one install left the button is hidden.
- No install can be in the retired shared bridge bottle; the box still names a bottle only when the folder lies in the game's own one.
- After the merge, run `graphify update .` in the main checkout.
- Uninstall deleting a bridge bottle that holds other things is its own todo,
  `2026-12-30-uninstall-deletes-a-bridge-bottle-holding-other-files.md`. The box here names the whole bottle, so it is not hidden.

## Self-Check: PASSED

The 12 key files exist and the five commits are ancestors of HEAD.
