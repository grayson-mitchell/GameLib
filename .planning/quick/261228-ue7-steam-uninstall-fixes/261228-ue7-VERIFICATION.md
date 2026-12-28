---
phase: quick-261228-ue7
verified: 2026-12-28T11:34:52Z
status: human_needed
score: 17/18 must-haves verified
behavior_unverified: 0
overrides_applied: 0
covered_files:
  - ".planning/quick/261228-ue7-steam-uninstall-fixes/261228-ue7-01-PLAN.md"
  - ".planning/quick/261228-ue7-steam-uninstall-fixes/261228-ue7-01-SUMMARY.md"
  - ".planning/quick/261228-ue7-steam-uninstall-fixes/261228-ue7-02-PLAN.md"
  - ".planning/quick/261228-ue7-steam-uninstall-fixes/261228-ue7-02-SUMMARY.md"
  - ".planning/quick/261228-ue7-steam-uninstall-fixes/261228-ue7-03-PLAN.md"
  - ".planning/quick/261228-ue7-steam-uninstall-fixes/261228-ue7-03-SUMMARY.md"
  - "public/locales/en/translation.json"
  - "src-tauri/Cargo.lock"
  - "src-tauri/crates/gamelib-app/src/mac32.rs"
  - "src-tauri/crates/gamelib-app/src/uninstall.rs"
  - "src-tauri/crates/gamelib-app/src/uninstall/steam.rs"
  - "src-tauri/crates/gamelib-app/tests/golden_uninstall.rs"
  - "src-tauri/crates/gamelib-downloads/src/actor.rs"
  - "src-tauri/crates/gamelib-downloads/tests/regressions.rs"
  - "src-tauri/crates/gamelib-steaminstall/src/delete.rs"
  - "src-tauri/crates/gamelib-steaminstall/src/uninstall.rs"
  - "src-tauri/crates/gamelib-steaminstall/tests/delegate_running_check.rs"
  - "src-tauri/crates/gamelib-steaminstall/tests/running_check.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/adoption.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/ops.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/route.rs"
  - "src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs"
  - "src-tauri/crates/gamelib-steamlaunch/tests/golden_adoption.rs"
  - "src-tauri/crates/gamelib-steamlaunch/tests/golden_install_route.rs"
  - "src-tauri/crates/gamelib-steampoll/Cargo.toml"
  - "src-tauri/crates/gamelib-steampoll/src/acf_copies.rs"
  - "src-tauri/crates/gamelib-steampoll/src/dispatch.rs"
  - "src-tauri/crates/gamelib-steampoll/src/running.rs"
  - "src-tauri/crates/gamelib-steampoll/src/running_scan.rs"
  - "src-tauri/crates/gamelib-steampoll/tests/acf_copies.rs"
  - "src-tauri/crates/gamelib-steampoll/tests/dispatch.rs"
  - "src-tauri/crates/gamelib-steampoll/tests/running_scan.rs"
  - "src-tauri/src/move_native.rs"
  - "src-tauri/src/steamlaunch_dispatch.rs"
  - "src-tauri/src/uninstall_native.rs"
  - "src/common/types/ipc/ipcSchemaSnapshot.json"
  - "src/common/types/ipc/native.ts"
  - "src/common/types/ipc/nativeChannels.json"
  - "src/frontend/components/UI/UninstallModal/__tests__/bottleToggle.test.tsx"
  - "src/frontend/components/UI/UninstallModal/index.tsx"
  - "src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/unconfirmedRow.test.tsx"
  - "src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx"
  - "src/frontend/screens/Game/GamePage/actions/__tests__/steamUninstallConfirm.test.ts"
  - "src/frontend/screens/Game/GamePage/actions/steamUninstallConfirm.ts"
  - "src/frontend/screens/Game/GamePage/actions/useUninstallActions.ts"
  - "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx"
  - "src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabSource.test.ts"
  - "src/frontend/screens/Library/components/GameCard/__tests__/uninstallFromCard.test.tsx"
  - "src/frontend/screens/Library/components/GameCard/index.tsx"
  - "src/frontend/screens/Settings/components/EnableSteamNativeDelete.tsx"
  - "src/frontend/screens/Settings/components/__tests__/EnableSteamNativeDelete.test.tsx"
covered_digest: "v4:sha256:ab6d8a0dde227830377efedb9ddf015f55953e59103f1eb892e4de001edd7e53"
human_verification:
  - test: "Windows and Linux, on each: Steam running and signed in, setting on. Uninstall from the game page, then another game from the library card menu (plan 01 live checks 1, 2)."
    expected: "No GameLib box; Steam's window asks. After accepting, the game leaves GameLib and Steam no longer lists it, without a restart."
    why_human: "Whether the real Steam client opens its window and drops the game is external behaviour. This is todo 2026-12-25."
  - test: "Windows and Linux, on each: the rest of plan 01 live checks 3 to 10 (Cancel in Steam's window; Steam closed; running game; Steam started while the box is open; Steam at its login screen; never-adopted install; setting off with Steam closed; the setting's help text)."
    expected: "As written in the 261228-ue7-01-SUMMARY.md list."
    why_human: "Needs a real Steam client, a real process probe and a real installed game."
  - test: "Windows and Linux, Steam closed: keep a file of an installed game open in another program and uninstall; close the program and uninstall again (plan 02 live check 4)."
    expected: "Fails after about a second with today's message, gamelib.log names the file, the game stays listed; the second uninstall removes it."
    why_human: "A real file lock and the real log file. On Linux an open file does not block removal, so the lock step is meaningful on Windows; on Linux use a folder without write permission."
  - test: "Linux only: plan 01 live checks 11 and 12 (Flatpak or Snap Steam package; compatdata and shadercache after a GameLib delete)."
    expected: "The process probe sees that Steam and the steam:// URL reaches it, or the failure is written down. Both folders remain."
    why_human: "The sandboxed Steam packages have never been observed."
  - test: "macOS: plan 01 live checks 13 and 14."
    expected: "Setting on: GameLib's box, then the helper removes the game, from page and card. Setting off: Steam's window only, now also from the card menu."
    why_human: "Real helper and real Steam. Check 14 also covers the one planned change of macOS behaviour (see truth 6)."
  - test: "macOS: plan 02 live checks 1 to 3 (two Mac Steam games running, uninstall the higher app id; uninstall after quitting; on any slow or failed uninstall read the warning in gamelib.log)."
    expected: "Refused as running; then removed; the log says what was left in the folder."
    why_human: "Real process table. The DirectoryNotEmpty failure of todo 2026-12-22 can not be made on demand."
  - test: "Any one system: plan 03 live checks 1 to 5 (cancel a paused Steam, GOG, Epic and Amazon download; cancel a queued one; cancel after a restart; cancel a running one)."
    expected: "Each started download is listed once as cancelled; the queued one that never started leaves no entry."
    why_human: "Real runners and the real Downloads page."
---

# Quick task 261228-ue7: Steam uninstall fixes, Verification Report

**Goal:** the four Steam uninstall and download-history todos are really fixed in the code.
**Verified:** 2026-12-28T11:34:52Z
**Status:** human_needed
**Re-verification:** No, initial verification

No gap was found in the code. What is left needs a real Steam client, a real game and the running app.

## Goal Achievement

### Observable truths

| # | Truth (short) | Status | Evidence |
| --- | --- | --- | --- |
| 1-1 | Win/Linux, Steam running: Steam's window, no GameLib box; Steam then no longer lists the game | UNCERTAIN (live) | GameLib's side is verified: `uninstall_route.rs` `native_rule` gives `Steam` while the client runs or is unknown, `steamlaunch_dispatch.rs` `delete_route_answer` answers `delegated`, page and card send no confirmation. That Steam drops the game can only be seen live. A never-adopted install still gets GameLib's box (locked decision). |
| 1-2 | Win/Linux, Steam closed, setting on: GameLib's box, then GameLib deletes | VERIFIED | Mode `gamelib` rows 3 in `golden_install_route.rs`; card box test sends `true` as fifth argument. |
| 1-3 | No Win/Linux delete without an accepted box | VERIFIED | `uninstall_route.rs`: `!mac && !confirmed` returns `delegate` before the rule is asked. Decode is strict (`ops.rs`, `uninstall_native.rs`); only `UninstallModal` (and the macOS-only `mac32.rs` reinstall) send `true`. Test `an_unconfirmed_uninstall_on_windows_and_linux_always_goes_to_steam`. |
| 1-4 | Running game refused before Steam is asked; failed check hands over | VERIFIED | `gamelib-steaminstall/src/uninstall.rs` `seen_running` and `delegate_to_steam`; `delegate_running_check.rs` 8/8 pass, asserting no URL, no poll, folder kept. |
| 1-5 | Library card behaves as the game page | VERIFIED | Both use `uninstallNeedsConfirm`; `uninstallFromCard.test.tsx` over the real menu and box. |
| 1-6 | macOS uninstalls as before | VERIFIED, with planned exceptions | Modes on macOS are unchanged and ignore `confirmed` (`the_uninstall_mode_on_macos_ignores_the_confirmation`); no probe. Exceptions, see below. |
| 1-7 | Help text says GameLib deletes only while Steam is closed | VERIFIED | `EnableSteamNativeDelete.tsx` and `translation.json` agree (tested). Never-adopted exception not explained (review IN-01). |
| 2-1 | A folder removal that fails once ends as removed | VERIFIED | `remove_copy_with`; `a_removal_that_errors_once_is_tried_again_after_a_second` and the real-block test in `tests/acf_copies.rs`. |
| 2-2 | Second failure: same error, manifest stays | VERIFIED | Returns `first`; manifest is removed last. |
| 2-3 | Log holds count and at most 20 relative names | VERIFIED | `leftover_names`; `log::warn!` passes the shell's log bridge, which takes WARN from every crate (`main.rs` `install_bridges`). |
| 2-4 | Second try passes every guard again | VERIFIED | The whole `remove_copy_pass` re-runs; planted link and second manifest tests. |
| 2-5 | macOS: higher app id refused while a second game runs | VERIFIED | `delete.rs` second read with `appId`, wired through `dispatch.rs`, `running.rs`, `running_scan.rs`. Test `a_running_game_is_refused_while_a_game_with_a_lower_app_id_also_runs` would fail without the second read. |
| 2-6 | A game with only a relative command line is refused | VERIFIED | Already true since the executable-path scan; now asserted. |
| 3-1 | Started download cancelled while paused or after a restart is listed as cancelled, every store | VERIFIED | `record_cancelled` in `actor.rs`; tests cover steam, gog, legendary, nile, cancel and remove. The todo's case (a persisted Steam head with no run) is covered. |
| 3-2 | Never-started download leaves no entry, also offline | VERIFIED | `start_time` gate; test includes the offline hold. |
| 3-3 | Exactly one entry per cancel | VERIFIED | `a_run_will_record` against `settled`; tests assert the list of history writes, including quit and exit. |
| 3-4 | Redistributables leave no entry | VERIFIED | `is_redist` in `record_cancelled` and `record_run`; running and paused tests. |
| 3-5 | A download that finished at the cancel is listed as finished | VERIFIED | `record_run`; `the_end_of_a_cancelled_run_records_cancelled_or_finished`. |

**Score:** 17/18 verified, 1 needs a live check.

That the named tests would fail without the fix was judged by reading each test against the code it covers. No mutation run was made, because this pass changes no source file.

### Truth 1-6: where macOS does differ

All are intended by another truth or by a locked decision. None is counted as a gap.

- Library card, setting off: `GameCard/index.tsx:383-404` now skips GameLib's box for a delegated route, so its "Erase settings" tick (on by default, `UninstallModal/index.tsx:46`) is no longer offered there and `false` is sent. Before, the card always opened the box. The game page already behaved this way. This is what truth 1-5 asks for, and it contradicts the literal wording of 1-6.
- Two games running: a second running read and process scan (truth 2-5).
- The box's Yes is off until the route answers (review WR-02).

### The four todos

| Todo | Verdict |
| --- | --- |
| Uninstall on Windows leaves the client listing it | Fixed in code; Steam's reaction is a live check. |
| First uninstall fails with DirectoryNotEmpty | The decided remedy is in (one retry after 1 s, names logged). The cause is still unknown. In the recorded case the next success was a manual one 12 s later, so whether 1 s is enough is unproven. |
| Running check misses a game | The recorded shape is covered and the two-games gap is closed. |
| Cancelled Steam install leaves no history entry | Fixed, for every store. |

The four files are still in `.planning/todos/pending/`.

### Artifacts and key links

`verify.artifacts`: 10/10 pass. `verify.key-links`: 7/7 verified. All three were also read in source; nothing is stubbed or orphaned.

### Behavioral spot-checks

Targeted runs with `CARGO_TARGET_DIR=/private/tmp/ue7-target-full`; the full suites were not repeated.

| Check | Result |
| --- | --- |
| steampoll `acf_copies::tests`; `acf_copies`, `running_scan`, `dispatch` | 18, 31, 19, 21 passed (1 ignored) |
| steaminstall `delegate_running_check`, `running_check` | 8, 14 passed |
| steamlaunch `golden_install_route`; `ops` confirmation decode | 11 and 1 passed |
| downloads `regressions` | 120 passed |
| gamelib-shell delete route and the two `uninstall_native` confirmation tests | 4 passed |
| gamelib-log lib | 90 passed |
| Jest, 7 touched suites | 175 passed |

Probe execution: none declared for this task.

### Requirements coverage

`QUICK-261228-ue7` is the only declared id, claimed by all three plans. It is covered by the truths above.

### Anti-patterns and notes

No TBD, FIXME, XXX, TODO or HACK was added by the diff.

| Where | Note | Severity |
| --- | --- | --- |
| `gamelib-app/src/uninstall.rs:309-328` | A hand-over counts as uninstalled: settings, logs and the fix file are removed even if the user then says No in Steam (review WR-04, deferred, todo filed). Older than this change, but Windows and Linux users with the setting on now reach it, the fix file on every hand-over. | Warning |
| `acf_copies.rs` retry | Repeats the guards of `remove_copy` only, not the running check or the safety check made above it in `delete.rs`. Accepted in review IN-02. | Info |

The other review dispositions marked fixed (WR-01, WR-02, WR-03, IN-03, IN-04) were seen in the source.

## Human Verification Required

None of these counts as a gap. The full steps are in the three SUMMARY files; the frontmatter carries them too.

**Windows and Linux**
1. Plan 01 checks 1 to 10: hand-over from page and card, Cancel in Steam, Steam closed, running game, Steam started while the box is open, login screen, never-adopted install, setting off, help text.
2. Plan 02 check 4: a blocked file, then uninstall again.

**Linux only**

3. Plan 01 checks 11 and 12: Flatpak or Snap Steam; compatdata and shadercache remain.

**macOS**

4. Plan 01 checks 13 and 14: helper route, and the card now showing Steam's window only with the setting off.
5. Plan 02 checks 1 to 3: two games running; read the log on a slow or failed uninstall.

**Any one system**

6. Plan 03 checks 1 to 5: the Downloads history after each kind of cancel.

---

_Verifier: Claude (gsd-verifier)_
