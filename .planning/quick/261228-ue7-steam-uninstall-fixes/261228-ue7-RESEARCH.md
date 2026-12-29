# Quick Task 261228-ue7: Steam uninstall fixes - Research

**Researched:** 2026-12-28 | **Domain:** Steam uninstall route, native file removal, running check, download history (Rust + React)
**Confidence:** HIGH for code paths (read this session); LOW for how the Windows/Linux Steam client behaves (no live probe).

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions
#### Uninstall on Windows and Linux (decided 2026-12-27)
- While the Steam client is running, GameLib hands the uninstall to it (`steam://uninstall/<appid>`), also with "Delete Steam games
  directly in GameLib" on. Steam's own box confirms, so GameLib shows none (told to the operator 2026-12-28).
- With Steam closed, GameLib deletes the game itself as today, after its own confirmation.
- macOS keeps its helper route.

#### Folder not empty (decided 2026-12-28)
- Wait about a second, try the folder removal once more, and write the names of any leftover files to the log. If the second try
  fails too, the error shows as today.

#### Cancelled downloads in the history (decided 2026-12-28)
- For every store: a cancelled download that had started is listed as cancelled, also when it was paused when cancelled.
- One that was still waiting its turn and never started leaves no entry.

#### Linux leftovers (decided 2026-12-28)
- When GameLib deletes a game itself, `compatdata/<appid>` and `shadercache/<appid>` both stay, as today. Saves may be in the first.

### Claude's Discretion
- Todo 3 may already be fixed: `41f68fc03c` (2026-11-18, quick 261118-uma) added a process scan by executable path to the on-demand
  running read, after the finding of 2026-11-07. Prove it with a test before changing anything; if a gap is left, close it.
- How "Steam is running" is read on each platform (reuse the check the launch and adoption code uses).
- The setting's help text, if it needs to say what happens on Windows and Linux.

### Deferred Ideas / Out of scope
`2026-12-20-quit-during-a-move-or-uninstall-does-not-ask.md` (batch 2), the files of the open Phase 100 plans 100-22 to 100-26,
and `2026-12-25-steam-game-end-not-seen-on-windows.md`.
</user_constraints>

## Summary

All four fit in existing seams. Three findings differ from the todos or CONTEXT: (a) the missing history entry is not a
Steam-versus-GOG difference; no download without a run in flight gets one, on any store; (b) the two recorded "running check
missed it" cases do not show a miss by today's code, but a different gap exists with two games running; (c) `remove_copy` is not
the removal used by the ordinary bottle or bridge uninstall. The one real safety risk is in item 1: Steam quitting between the
route query and the uninstall would delete files nobody confirmed. Only an explicit "confirmed" argument rules that out.

Paths below are under `src-tauri/crates/` unless they start with `src/` (frontend) or `shell:` (`src-tauri/src/`).

## Architectural Responsibility Map

| Capability | Primary tier | Secondary |
|---|---|---|
| "Delete or hand over" rule | Rust `gamelib-steamlaunch` | shell route query |
| Whether a confirm is shown, and saying it was | Frontend | Rust enforces |
| Folder removal retry | `gamelib-steampoll` | - |
| Running-game check | `gamelib-steampoll` scan | `gamelib-steaminstall` decision |
| Cancelled history | `gamelib-downloads` actor | - |

## 1. Hand-over on Windows and Linux

### The running check
- Use `list_steam_client_pids(ctx, host)` (`gamelib-steamlaunch/src/adoption.rs:726`): Windows `tasklist /FI IMAGENAME eq steam.exe`,
  Linux `pgrep -x steam`, `None` when the probe fails or times out. The adoption restart already reads `None` as running
  (`adoption.rs:790`). Do the same: **unknown = running** (hand over). [VERIFIED: code]
- Not the registry/pid files: `ActiveProcess\ActiveUser` (`gamelib-steampoll/src/adoption_evidence.rs:209-219`) says signed in, not
  running, and no code reads a `steam.pid`.
- It does **not** tell a signed-in client from one at the login screen. Signed-in evidence exists (`ActiveUser`, `connection_log.txt`)
  but the decision says "running". What Steam does with `steam://uninstall` while signed out is unobserved [ASSUMED: nothing]; the
  poll then ends in "Make sure Steam is signed in".
- Flatpak/Snap: discovery handles their roots (`gamelib-steamfiles/src/discover.rs:65-90`). That host `pgrep -x steam` sees their
  processes and that `steam://` reaches them is [ASSUMED]; spike 088 covered the Debian package only. GameLib ships AppImage on
  Linux (`src-tauri/tauri.conf.json:46`), so it is not itself sandboxed.

### The two readers
- `uninstall_native` (`gamelib-steamlaunch/src/uninstall_route.rs:164-184`): `gamelib_delete` -> mode `gamelib`; else
  `uninstall_unadopted`, else `delegate`.
- `delete_route_answer` / `delete_route_reply` (`shell:steamlaunch_dispatch.rs:1411-1462`): native root and setting on ->
  `gamelibDelete`; pending record -> closed; else `delegated`. Its doc says "no Steam pid probe"; it gains one.

Write one function, used by both: `hands_to_steam = platform != "darwin" && pids != Some(empty)`.

### Unadopted installs
The hand-over must not beat the unadopted direct removal: a running Steam that never adopted the install ignores
`steam://uninstall` (`adoption.rs:2005-2014`). So setting on + Steam running follows the setting-off branch, on Windows and Linux.
But mode `direct` has no running-game check, unlike `gamelib` (`gamelib-steaminstall/src/uninstall.rs:222-226`). With the setting
on, pass mode `gamelib` for the unadopted case (on Windows/Linux it runs the check, gets `unsupported-platform`, then deletes).

### The race between query and uninstall

| Query answered | State at uninstall | Today's arguments | With a `confirmed` flag |
|---|---|---|---|
| delegated (no box) | Steam closed, setting on | **deletes unconfirmed** | delegate: starts Steam, Steam's box |
| delegated (no box) | a pending record appeared | deletes unconfirmed (tiny window) | delegate |
| gamelibDelete (confirmed) | Steam running | delegate, a second box | same, safe |
| failed/closed (confirmed) | any | as today | same |

**Rule: on Windows and Linux, GameLib deletes nothing unless the call says the user confirmed; otherwise it delegates.** macOS
ignores the flag. Add an optional 5th argument to `uninstall` (e.g. `steamDeleteConfirmed`), true only from the accepted
`UninstallModal`, carried to `SteamRouteRequest` (`gamelib-app/src/uninstall/steam.rs:57`) and `steamlaunch_uninstall`. Serialize
with `skip_serializing_if` when false so the `gamelib-app` uninstall goldens stay byte-equal. A backend memo of the last query
answer would avoid the contract change but is stateful and can be stale.

### Other callers and text that assume GameLib deletes (or confirms)
- **Library card context menu** opens `UninstallModal` for every Steam game without asking the route
  (`src/frontend/screens/Library/components/GameCard/index.tsx:371-373,576`). A delegated uninstall from there shows GameLib's box
  **and** Steam's, against the decision. Share the skip logic of `useUninstallActions.ts:47-70` (the game page already does it).
- `UninstallModal/index.tsx:88-96` reads only `gamelibDelete` for its "deletes its files" wording; correct once the query changes.
- `help.steam_native_delete_other` (`EnableSteamNativeDelete.tsx:42`, `public/locales/en/translation.json:535`) says GameLib
  deletes without Steam's window. New text: GameLib deletes only while Steam is closed; while Steam runs, Steam's own window opens.
- `steamRemoveAllCopies` also deletes the native copy while Steam runs. Not covered by the decision (see Operator questions).
- DLC list uninstall is Legendary-only; no other caller of `uninstall_in_process` was found.

### Running game, and what the user sees
- `delegate` has **no** running-game check (`gamelib-steaminstall/src/uninstall.rs:176-188`). "Quit it, then uninstall again" no
  longer appears on Windows/Linux while Steam runs; Steam's box is the only guard (its behaviour there is unobserved; live-check).
- Tile shows "uninstalling" (`gamelib-app/src/uninstall.rs:284`). Poll: 3 s x 40 = **120 s** without the ACF changing
  (`gamelib-steampoll/src/constants.rs:13,28`, `uninstall.rs:135-156`), then tile `done` plus "Steam didn't start the uninstall.
  Make sure Steam is signed in, then try again."
- Cancel in Steam's box and "Steam shows nothing" look identical: the same notice after 120 s (misleading after a cancel).
- Accepting Steam's box after 120 s: the poll is gone; the badge flips at the next focus diff (`gamelib-steamlib/src/reconcile.rs`)
  [ASSUMED from its module doc].
- Pre-existing: if a modal ticked "remove settings", settings and logs are removed right after the hand-off even if the user then
  cancels in Steam (`gamelib-app/src/uninstall.rs:319-325`).

### Tests and goldens that pin today
- No test drives the Native branch of `uninstall_route.rs`; add them (running/closed/unknown x setting x confirmed x pending).
- `shell:steamlaunch_dispatch.rs` tests `..._delete_route_answers_as_the_ts_handler_did` and `..._reads_the_root_the_setting...`
  (from :2737) change signature; the second runs with the host platform, so script the probe.
- Unchanged if modes and the bottle arm are untouched: `gamelib-steamlaunch` `route--uninstall-native-*` and
  `adoption--uninstall-*` goldens, `bottled_no_widening.rs`, `gamelib-steaminstall` `golden_uninstall.rs`. If
  `uninstall_unadopted` gains a mode parameter, update its call in `golden_adoption.rs:297`.
- Frontend: `steamUninstallConfirm.test.ts`, `EnableSteamNativeDelete.test.tsx`, `installTabRows.test.tsx`,
  `UninstallModal/__tests__`; add a GameCard case.

## 2. Folder not empty

**std behaviour** (Rust 1.99.1 `library/std/src/sys/fs/unix.rs`, `remove_dir_all_recursive`, the macOS implementation) [VERIFIED:
downloaded source for the local toolchain version]: it reads each directory and unlinks as it goes; any child error other than
`ENOENT` returns at once; then `unlinkat(AT_REMOVEDIR)`. A file added after the listing passed makes that last call fail with
`ENOTEMPTY`, which returns immediately. Unvisited siblings and all parents stay. A second call re-walks the rest. The manifest is
deleted last (`acf_copies.rs:526-537`), so it is still there.

**Callers and thread.** `remove_copy` (`gamelib-steampoll/src/acf_copies.rs:445`) <- op `steampoll_acf_remove_copy` <- native
uninstall (`gamelib-steaminstall/src/delete.rs:594-615`) and "Remove all copies"
(`gamelib-steambridge/src/maintenance/remove_all.rs:247`). It runs on a plain thread with a claim and a registrant
(`shell:uninstall_native.rs` `uninstall_with`; `uninstall_route.rs:126`), no mutex held. A 1 s `std::thread::sleep` fits the 5 s
exit budget; skip the retry if `gamelib_core::shutdown::global().token()` is cancelled.

**Guards.** Re-run them: retry the whole `remove_copy` body, not just `remove_dir_all`. That re-reads ACF state (download
started), installdir shape, `guard_install_root` (symlink) and the shared-manifest scan. The cross-store safety check is in the
caller (`delete.rs` `refuse_unsafe_copy`) and is not re-run; accept for a 1 s window. Retry only after the `remove failed` arm.
If the second pass answers anything but `Removed`, return the **first** failure (`delete_failed: true`), or a half-deleted game is
reported as merely "refused".

**Logging.** The failure is `eprintln!` only today (`acf_copies.rs:528`), so it is not in `gamelib.log`. Add `log = "0.4"` to
`gamelib-steampoll` and `log::warn!` after the first failure (and the second): total leftover count and at most 20 names,
**relative to the install folder**, newest mtime first (std leaves unvisited files too, so the late writer must sort to the top),
no symlink following, no absolute path.

**Bottle/bridge.** Ordinary bottle uninstall uses `safety_remove_tree` -> one `remove_dir_all`, no retry
(`gamelib-safety/src/remove.rs:447-456`). Ordinary bridge uninstall removes the per-game bottle through
`engine_bottle_remove_bridge`. Neither goes through `remove_copy`; both are macOS-only and outside this decision.

**Test.** Add a seam (`remove_copy_with(remove_fn, sleep_fn)`): fail once with `DirectoryNotEmpty` then succeed; fail twice; a
symlink or second manifest planted during the sleep; log names are relative and capped.

## 3. Running check

**Chain** [VERIFIED]: `decide_native_delete` (`gamelib-steaminstall/src/delete.rs:286`) -> `steampoll_read_running_app_id
{strict:true}` (`gamelib-steampoll/src/dispatch.rs:465-486`) -> `read_running_app_id_or_process_scan` (`running.rs`; macOS scans
when `registry.vdf` reads 0) -> `scan_running_app_id` (`running_scan.rs:161`) -> then the `ps` folder check (`delete.rs:297`) ->
then the helper.

**The recorded cases.**
- WazHack, gate D 2026-11-07: predates both checks. Quick 261107-td5 added the `ps` check for it, and the re-run (11-08 06:10:29)
  refused (`todos/completed/2026-11-05-gamelib-native-steam-game-delete.md`). The scan came 11-18.
- Golden `...steam-error-16-running`: a **scripted** read reply of 0 and a `ps` table with no game in it. It never runs the scan,
  keeps passing, and is not evidence of a miss.

**Limits.** Relative `argv[0]`: covered (`proc_pidpath`). Bash launcher with a child inside the folder: covered. Several libraries
and symlinked library: covered (`tests/running_scan.rs`). Executable path unreadable: that pid is skipped even when strict; other
users only [ASSUMED]; leave. A game whose only process is outside the folder (system interpreter): missed by the scan, caught by
`ps` only if argv holds the absolute path; Steam's error 16 remains; leave.

**Gap left.** The scan returns only the **lowest** appId (`running_scan.rs:148`). With two games running and the target not the
lowest, the id comparison misses; `ps` then catches only an absolute argv. With a relative argv and the helper unavailable (Steam
closed or signed out), the running game is deleted.
**Smallest fix:** an optional preferred `appId` on the op and `app_id_from_exe_paths` (answer it when it is among the matches);
`delete.rs` asks a second time only when the first answer is non-zero and is not the target, on macOS. Existing goldens then do not
move (the only non-zero reply in them is the target itself). Test: two fixture games, target higher, through the real scan with a
scripted lister; one more case proving the single-game WazHack shape already refuses.

## 4. Cancelled history

**Cause** [VERIFIED: code + 98.5-UAT item 26]. History is written only when a run settles (`gamelib-downloads/src/actor.rs:1090`).
Dinkum was a persisted Steam head after a restart: `start_or_defer` returns without spawning a run (`actor.rs:928-944`), so
`cancel` had nothing to settle. At the UAT commit (`7e54dbe47e`) `cancel` removed and deleted, with no history write; GOG Alan
Wake had a run. Neither `be46f33c9d` nor `27b58282f8` fixed it; `27b58282f8` added more no-run states (a paused run settles and
returns at `held`, `actor.rs:1071-1076`).

| Cancel of (any store) | Path today | Entry today |
|---|---|---|
| running | `stop(Cancelled)` -> settle -> `add_to_finished` | one |
| paused, run not yet settled | `mark_stopped` upgrades -> settle | one |
| paused, run settled | no run | **none** |
| persisted Steam head, not resumed | no run | **none** |
| offline hold, had started | no run | **none** |
| paused non-head via the remove button (`removeFromDMQueue` -> `Actor::remove`, `actor.rs:640-670`) | `remove_from_queue` only | **none** |
| never started (waiting, or held offline before start) | no run | none (correct) |

**Fix.** One helper `record_cancelled(target)`, called from `cancel()` and from the non-in-flight branch of `remove()`, after the
entry left the queue: write `DmStatus::Abort` with `endTime = now` only if `start_time(target).is_some()`, the entry is not the
GOG redistributables, and **no** run in `self.runs` is `same_entry` (else the settle writes it: that gives exactly one). Do not
reuse `cancel`'s `started` (`actor.rs:1330`): it counts `current`, which an offline hold sets for a never-started head. Also skip
`add_to_finished` in `settled` when `stop == Cancelled` and the entry is redist (today a cancelled redist run is recorded).

- Quit: `settled` returns first (`actor.rs:1048`), nothing recorded. Unchanged.
- Re-enqueued while the cancelled run is still aborting: superseded, nothing recorded (`actor.rs:1054`; test
  `re_enqueue_of_a_cancelled_head_waits_for_its_abort`). Unchanged. Queued again *behind* another download, it is recorded
  (`requeued`, `actor.rs:1087-1100`); a later run replaces that entry (`finished::upsert_finished`), so never two.
- `startTime`: stamped before each run (`actor.rs:946`), saved with the queue, kept when `add` replaces the entry (~:589),
  renderer value 0 reads as none (`element.rs:92-95`). A resume overwrites it with the later time.
- UI already shows `abort` as "Canceled". No IPC or i18n change.

**Tests** (`tests/regressions.rs`): paused+settled cancel and remove (the first half of
`a_cancel_or_a_removal_of_a_paused_download_moves_the_queue_on` should now assert `["a:abort"]`); deferred Steam head with
`startTime`; offline-held and waiting entries record nothing; redist records nothing. No queue golden does pause-then-cancel
(scanned their `do` steps), so none should move.

## Overlap, gates, plan split

| Item | Files | Overlap |
|---|---|---|
| 1 | `steamlaunch` route + ops args, shell dispatch and `uninstall_native.rs`, `gamelib-app`, IPC contract, frontend, en locale | largest; none with 2-4 |
| 2 | `gamelib-steampoll/acf_copies.rs`, its `Cargo.toml`, `Cargo.lock` | crate shared with 3, files differ |
| 3 | `gamelib-steampoll/running_scan.rs`, `running.rs`, `dispatch.rs`; `gamelib-steaminstall/delete.rs` | as above |
| 4 | `gamelib-downloads/actor.rs` and tests | none |

All four can run side by side. Item 1 gates: `pnpm gen:ipc-contract` / `pnpm check:ipc-contract` (`nativeChannels.json`,
`src/common/types/ipc/native.ts`, `ipcSchemaSnapshot.json`), `pnpm codecheck`, i18n: changing an existing English value needs the
code default and `translation.json` edited together (other locales keep old text). Closing todos moves files
(`pnpm planning-gates`). Run `graphify update .` after.

## Don't Hand-Roll

| Problem | Use |
|---|---|
| Steam client probe | `list_steam_client_pids` |
| Handing over | existing mode `delegate` and uninstall poll |
| Retry guards | the whole `remove_copy` body |
| History replace-or-append | `add_to_finished` / `upsert_finished` |

## Package Legitimacy Audit

No new package in the tree: `log = "0.4"` is already used by `gamelib-steaminstall`, `-steamlaunch`, `-steambridge`
[VERIFIED: their `Cargo.toml`]. Legitimacy check not run.

## Validation Architecture

Framework: `cargo test` (from `src-tauri/`) and Jest (`pnpm test`).

| Item | Command |
|---|---|
| 1 | `cargo test -p gamelib-steamlaunch -p gamelib-app -p gamelib-shell`; `pnpm test -- UninstallModal steamUninstallConfirm EnableSteamNativeDelete GameCard` |
| 2, 3 | `cargo test -p gamelib-steampoll -p gamelib-steaminstall` |
| 4 | `cargo test -p gamelib-downloads` |

No Wave 0 gaps. Live checks (Windows and Linux): Steam running, setting on: only Steam's box, client stops listing the game;
Steam closed: GameLib box, files gone; cancel in Steam's box; running game. Environment audit skipped (no new dependency).

## Security Domain

V5 applies: appId stays numeric before any URL or path (`uninstall.rs` `uninstall_native`); the new argument is a strict boolean
that can only narrow deletion (absent = not confirmed on Windows/Linux). Tampering risk on delete: keep all `remove_copy` guards on
the retry. Information disclosure: log relative names only, capped. V2, V3, V4, V6 do not apply.

## Assumptions Log

| # | Claim | Risk if wrong |
|---|---|---|
| A1 | `pgrep -x steam` sees Flatpak/Snap Steam and `steam://` reaches it | GameLib deletes under a running Steam (today's behaviour) |
| A2 | Signed-out Steam does nothing visible with `steam://uninstall` | only the notice wording |
| A3 | Steam's box guards a running game on Windows/Linux | files of a running game removed by Steam |
| A4 | Focus diff flips a late-accepted uninstall | stale "installed" badge until Refresh |

## Operator questions (recommended default in brackets)

1. "Remove all copies" while Steam runs on Windows/Linux: hand over too? [leave, file a todo]
2. After a cancel in Steam's box, GameLib says "Steam didn't start the uninstall" 2 minutes later. Keep? [keep]
3. A Steam at its login screen counts as running? [yes, as decided]
4. Running-game refusal disappears while Steam runs on Windows/Linux. Keep GameLib's own check before handing over? [no; live-check]

## Sources

Primary (HIGH): repository files at the lines cited; Rust 1.99.1 `sys/fs/unix.rs`
(github.com/rust-lang/rust, tag 1.99.1); `.planning` records named above; spike 087/088 reference
(`spike-findings-gamelib/references/steam-native-install.md`).

**Valid until:** 30 days, or the next change to the uninstall route or the downloads actor.
