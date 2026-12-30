---
phase: quick-261231-cdj
plan: 01
subsystem: steam-bridge
tags: [uninstall, crossover-bottle, data-loss, tauri, react]
status: complete
requires: []
provides:
  - "`scan_bridge_bottle` and `BottleContents { found, complete }` in gamelib-steaminstall, with the `allows_deleting` rule"
  - "A keep-the-bottle choice in Uninstall and in Remove all Steam installs"
affects: [steam uninstall, steam install dead ends, steam remove-all-copies, ipc contract]
tech-stack:
  added: []
  patterns:
    - "A bridge bottle is deleted only when everything found in it now was in the report the user was shown"
key-files:
  created:
    - src-tauri/crates/gamelib-steaminstall/src/bridge_contents.rs
    - src/frontend/screens/Game/GamePage/actions/bridgeBottle.ts
    - src/frontend/components/UI/BridgeBottleChoice/index.tsx
  modified:
    - src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs
    - src-tauri/crates/gamelib-steambridge/src/maintenance/remove_all.rs
    - src-tauri/crates/gamelib-steambridge/src/install/flow.rs
    - src-tauri/src/steam_bridge_native.rs
    - src/frontend/components/UI/UninstallModal/index.tsx
    - src/frontend/screens/Game/GamePage/components/InstallTab/SteamInstallsConfirm.tsx
decisions:
  - "The comparison is a multiset: each name found now must be in the shown report as many times"
  - "A caller that showed nothing may delete only a bottle that scans complete and empty"
  - "A sweep entry's bottleContents is a required member; null means keep the bottle"
metrics:
  duration: "about 45 min, then about 40 min of review fixes"
  completed: 2026-12-31
  tasks: 3
actuals:
  tokens: 78100
  tasks: 3
  commits: 6
commits: 6
plan_head_before: 9f2188119eb573fa7b6f8ed2157360d8b17d374b
plan_head_after: 14a790dde1c46d3821a2f7d2f33560b28dceeef4
---

# Quick 261231-cdj: Warn before uninstall deletes a bridge bottle that holds more than the game

Both boxes that can delete a `GameLibSteamBridge-<appId>` bottle now name what else is in it, or say that it could not be checked,
and offer to keep it. A bottle that holds more than was shown is not deleted.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 | `b8101140a5` | Scan the bottle and name the findings in the uninstall box |
| 2 | `59f60d3df4` | Keep the bottle (only the game goes); install dead ends never delete a bottle holding more |
| 3 | `067f88b48a` | The same scan and choice for "Remove all Steam installs"; todo moved to `completed/` |
| Review | `cfe5dddcf4` | CR-01: name a user folder that directly holds a program |
| Review | `266b121097` | WR-01 to WR-06, IN-02 to IN-04 |
| Review | `14a790dde1` | Todo Progress section |

## Callers of `REMOVE_BRIDGE_OP`, and the scan of each

| Caller | Scan right before it |
| ------ | -------------------- |
| Uninstall: `remove_the_bottle`, `maintenance/uninstall.rs` | `scan_bridge_bottle`, compared with the report the box showed (or "nothing shown") |
| Sweep: `remove_bridge_bottle`, `maintenance/remove_all.rs`, called from `remove_copy` | `remove_copy` scans before any file goes and again right before this call |
| Install dead ends: `remove_bridge_bottle`, `install/flow.rs` | Scans; the engine op runs only on a clean and complete result, else only the game is removed |

## Review fixes

`261231-cdj-REVIEW.md` found 11 things. Each was checked against the code and all of them held. Every new test was seen to fail first,
except the IN-04 test, which covers behaviour that was already right: it was proven to fail by breaking the second comparison for one run.

| Finding | Outcome |
| ------- | ------- |
| CR-01 | Fixed. A folder of `users/<name>`, or `AppData/Local/Programs`, that holds an `.exe` itself is named, and its program folders are still named beside it |
| WR-01 | Fixed. "No game" now needs `copy_confirmed_gone`, after the manifest read and also after a remover that answers `absent`. The dead end's log line says which of four ends it was |
| WR-02 | Fixed. `steambridge_uninstall:delete-failed`, which ends in the `uninstall-failed` notice |
| WR-03, IN-03 | Fixed with one text that is true for new content and for a check that did not finish, in both boxes. The sweep answers `contentsChanged` |
| WR-04 | Fixed. The sweep answers `bottleChanged`, and the shell pushes `uninstall-bottle-kept`, which advises no deletion |
| WR-05 | Fixed. The box and the two bottle notices show `~/Library/Application Support/CrossOver/Bottles/<name>` |
| WR-06 | Fixed. Empty and damaged manifest rows |
| IN-01 | Not fixed, recorded under Limits |
| IN-02 | Fixed. `steambridge_uninstall:unfinished` and `uninstall-refused-unfinished`, only when the manifest gives a numeric state |
| IN-04 | Test added: a sweep over a real game and manifest, then one engine call |

Deviations in the review round:

- WR-05 was also applied to the `uninstall-bottle-left` notice from quick 261230-l5r, which sent the user to CrossOver in the same way.
- The bottle folder constant in `bridgeBottle.ts` has an `i18n-gate-exempt:` comment (the gate's per-statement form): the space in
  "Application Support" reads as prose to `hardcodedStringGate`. The gate and its allowlist are unchanged.
- The dead end's log line is tested on the function that words it. The install hygiene test installs no safety context, so it cannot
  reach the other endings.
- A `git checkout -- <file>` on one of my own edits ran `.husky/post-checkout`, which runs `pnpm i` and `pnpm download-helper-binaries`.
  No tracked file changed. This worktree now has the gitignored runner binaries in `public/bin/`.

Verify results on the final tree:

| Command | Result |
| ------- | ------ |
| steamlaunch `--lib`, `golden_install_route` | pass (186, 21) |
| steambridge, the plan's named targets | pass (lib 1400, all others 0 failed) |
| whole `gamelib-shell` | pass (2304, 2 ignored) |
| `gamelib-app --lib`, `golden_uninstall` | pass (168, 14) |
| `gamelib-steaminstall --lib` | pass (99) |
| Frontend jest, 11 suites | pass (488) |
| `check:ipc-contract`, lint-translations (baseline rewritten for 2 keys), churn guard, codecheck, jestMockCeiling, lint, find-deadcode, planning-gates | pass |
| Whole Meta project | 4844 passed, 1 failed: `cargoFeatures` (`zcheapstr`, confirmed on main by the orchestrator) |
| Recorded fixtures diff, todo check, scan function count (1), prettier, clippy and fmt (host) | pass |
| clippy `x86_64-pc-windows-gnu` | fail: only the older `head_cloud_notice` import |

The Rust suites and clippy ran before the last renderer-only change; the renderer and static checks and the whole Meta project ran after it.
`downloadHelperBinaries` passes here now, because of the download above.

## Verify results before the review

Tasks 1 and 2: every command of both verify blocks passed before each commit. One exception at the time of Task 1: the Meta
`genI18nGateScope` `A-17 ANTI-ROT` test reads `git diff <base> HEAD`, so it failed before the commit and passed after it.

Task 3, on the final tree:

| Command | Result |
| ------- | ------ |
| steamlaunch `--lib`, `golden_install_route` | pass (186, 21) |
| steambridge, the plan's named targets | pass (lib 1394, all others 0 failed) |
| whole `gamelib-shell` | pass (2302, 2 ignored) |
| `gamelib-app --lib`, `golden_uninstall` | pass (168, 14) |
| Frontend jest, 5 suites | pass (273) |
| `check:ipc-contract` | pass |
| Whole Meta project | 4842 passed, 3 failed: see below |
| lint-translations, churn guard, codecheck, jestMockCeiling, lint, find-deadcode, planning-gates | pass |
| Recorded fixtures diff, todo check, prettier, clippy and fmt (host) | pass |
| clippy `x86_64-pc-windows-gnu` | fail, older than this work: see below |

The three Meta failures:

- `rustSourceRules`, "gamelib-steaminstall has no remove_dir_all": mine. The new scan module's tests deleted trees. They now move the
  folder away instead. Re-run: `rustSourceRules` 102 passed, steaminstall `bridge_` 24 passed. The whole Meta project was not run again
  after this test-only change.
- `cargoFeatures`, the Cargo.lock crate-name pin: `Cargo.lock` and the test are unchanged from base `9f2188119e`.
- `downloadHelperBinaries`, the freshness test: `ENOENT` on `public/bin/.release_tags`, a gitignored download that this worktree does not
  have. The test and `meta/downloadHelperBinaries.ts` are unchanged from base.

The Windows clippy failure: `crates/gamelib-steambridge/tests/head_rig/mod.rs:23` imports `seed_clone_tree`, which is `#[cfg(unix)]`, so
the `head_cloud_notice` test target does not compile for Windows. Both files are unchanged from base. With `--keep-going` it is the only
error in the four crates.

## Deviations from Plan

Reading "delete less" where the code and the plan disagreed, and test adjustments:

1. [Rule 1] `golden_uninstall` had an assertion that the bottle is never an argument of the op. It was adjusted for the new report
   argument (Task 1).
2. [Rule 1] The existing `uninstall_native` "too long" argument vector went from 6 to 7 arguments, since 6 are now legal (Task 1).
3. [Rule 2] A manifest reached through a link is treated as unreadable, so the report is incomplete (Task 1).
4. The uninstall box reads the route before `getGameInfo`, so the findings show even if the game cannot be read (Task 1).
5. A non-numeric id has no bridge bottle, so the scan reports it as clean (Task 1).
6. [Rule 2] `remove_only_the_game` also refuses when the bridge `steamapps` root is not resolved (Task 2).
7. The install hygiene test's dead-end setup now writes a manifest, so the older dead-end scenarios still reach engine removal (Task 2).
8. `install/test_fakes.rs` was changed and is not in the plan's file list (Task 2).
9. [Rule 2] A confirmed bridge entry without a report counts as "nothing shown", so only a clean bottle goes. The sweep's
   `bottleContents` member is required: a missing member had decoded as null, and an existing strictness test caught it (Task 3).
10. `remove_copy` log lines during an uninstall keep the `steambridge_remove_all_copies` prefix.

## Limits

- Not looked into: `drive_c/windows`, `ProgramData`, `AppData` other than `AppData/Local/Programs`, and anything inside the game's own
  folder, mods included.
- In a user's folders, named are: a folder (`Desktop`, `Documents`, or the user's own) that holds an `.exe` itself, and each child folder
  of it that holds one within 3 levels. Not named: a loose `.exe` directly in `users/<name>`, a folder with no `.exe` (data only, or a game
  started some other way), and one whose `.exe` lies more than 3 levels down.
- The report is names only. Something added inside an already listed folder after the box opened is not new to the comparison.
- The final scan was run read-only over the 36 real bridge bottles on this Mac (orchestrator, 2026-12-31): all 36 came back complete with
  nothing found, so no false alarm. None of them holds extra content, so finding something in a real bottle is still unproven.
- IN-01: a folder with the game's own name, put into `steamapps/common` after the bottle was kept, counts as the game's own at the next
  install, so a CEG or win64 dead end can delete the bottle with it.
- Saves are not detected. Whenever the bottle goes, the box says that saves in it go.
- T-cdj-12 (accepted): the few seconds in which the engine stops the wineserver and deletes are not covered by the last scan.
- No GameLib button deletes a kept bottle later; the texts say where it is.

## Owed

Live checks in the app, none run (the scan behind check 1 was run on the real bottles, see Limits; the box itself was not opened):

1. Open the uninstall box for several real bridge games, note anything normal that is listed, close with No.
2. In a throwaway bridge game with an extra folder in `steamapps/common`, uninstall with the bottle kept, look that the folder is there,
   reinstall.
3. Add a folder while the box is open, press Yes, look for the notice and that nothing went.
4. The same box in "Remove all Steam installs".

Also: `graphify update .` in the main checkout. `STATE.md` and `ROADMAP.md` were not edited.

## Known Stubs

None.

## Self-Check: PASSED

`b8101140a5`, `59f60d3df4`, `067f88b48a`, `cfe5dddcf4`, `266b121097` and `14a790dde1` are ancestors of HEAD; the three created files exist.
