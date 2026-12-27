---
phase: quick-261227-hqe
verified: 2026-12-27T03:44:42Z
status: passed
score: 9/9 must-haves verified
covered_files:
  [
    '.planning/quick/261227-hqe-downloads-fix-three-todos-in-planning-todos-pending-read-eac/261227-hqe-PLAN.md',
    '.planning/quick/261227-hqe-downloads-fix-three-todos-in-planning-todos-pending-read-eac/261227-hqe-SUMMARY.md',
    'meta/i18nCatalogPresenceBaseline.json',
    'public/locales/en/gamelib.json',
    'src-tauri/crates/gamelib-downloads/src/actor.rs',
    'src-tauri/crates/gamelib-downloads/src/element.rs',
    'src-tauri/crates/gamelib-downloads/src/handle.rs',
    'src-tauri/crates/gamelib-downloads/src/notify.rs',
    'src-tauri/crates/gamelib-downloads/src/run.rs',
    'src-tauri/crates/gamelib-downloads/tests/common/fakes.rs',
    'src-tauri/crates/gamelib-downloads/tests/golden_queue.rs',
    'src-tauri/crates/gamelib-downloads/tests/regressions.rs',
    'src-tauri/crates/gamelib-gog/src/redist.rs',
    'src-tauri/crates/gamelib-gog/src/runner.rs',
    'src-tauri/crates/gamelib-gog/tests/golden_install.rs',
    'src-tauri/src/downloads_dispatch.rs',
    'src-tauri/src/downloads_host.rs',
    'src-tauri/src/steamlib_dispatch.rs',
    'src/common/types.ts',
    'src/common/types/ipc/ipcSchemaSnapshot.json',
    'src/common/types/ipc/native.ts',
    'src/common/types/ipc/nativeChannels.json',
    'src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/status.test.ts',
    'src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/waitingRow.test.tsx',
    'src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx',
    'src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts'
  ]
covered_digest: 'v4:sha256:2789c101a691851d709ef7428124e5090a643a01375feaac41bee188238b5707'
behavior_unverified: 0
overrides_applied: 0
re_verification:
  previous_status: gaps_found
  previous_score: 7/9
  gaps_closed:
    - 'Pausing the running download starts the next waiting one; the paused one stays in the queue, marked paused'
    - 'A lost connection holds the whole queue, and a download queued offline behind others waits, even when all of them are paused; coming back online starts them without resuming what the user paused'
  gaps_remaining: []
  regressions: []
---

# Quick 261227-hqe: Verification Report

**Item goal:** fix three download todos (pause or removal starts the next download; a failed GOG download is not listed as finished; a notification names the game), with regression tests.
**Status:** passed
**Re-verification:** Yes, after gap closure

## Re-verification (2026-12-27, main at d547a6d8d4)

Both failed truths now hold, findings 2 and 3 are fixed, and the stale index in finding 4 is fixed. No blocker or warning is left. What remains is listed as info.

| Truth | First pass | Now | Evidence |
| --- | --- | --- | --- |
| 1 | FAILED | VERIFIED | `a_cancelled_run_keeps_the_download_queued_again_and_then_paused`; probe |
| 6 | FAILED | VERIFIED | `a_cancelled_run_keeps_the_download_queued_again_and_then_held_offline`; probe |
| 2-5, 7-9 | VERIFIED | VERIFIED | Crate tests, both Jest files and the downloads shell tests pass |

### Probes against the merged code

| Case | Result |
| --- | --- |
| Finding 1: cancel, re-queue, pause, old run ends | `a` stays queued and paused |
| Finding 1: cancel, re-queue, offline, old run ends, online | `a` stays queued and runs |
| Finding 1: the same behind another download, with and without a pause | `a` stays queued |
| Finding 2: cancel and remove of a paused redistributables entry behind a paused head | `w` starts |
| Second cancel after the re-queue (waiting, paused, behind another; cancel and remove) | Removed, not started again |
| Cancelled run ends as done after the re-queue | Recorded as finished; the new entry stays and runs on Resume |
| Resume, and Resume by name, in that window | The download runs once the old run ends |
| The other download ends before the cancelled run | `a` starts, or stays queued if paused |
| Redistributables cancelled, then pulled back by another game | One entry; it runs again. The first game starts without it, as the plan says |
| Unsaved cancel, the retry saves | Entry removed, next download starts, not started again |
| Unsaved cancel, then Resume by name with the entry behind another | Kept, waits its turn |
| Unsaved cancel, the retry fails too | Entry stays; the next queue event starts it again (info 3) |

### Finding 2: is the narrower fix enough?

Yes. A removal below the head can only unblock an entry that something else in the queue was blocking. `may_start` has three blocks: the entry's own pause, a cancelled run of the same entry, and a paused `gog-redist` ahead of it. Only the last depends on another entry. The other holds (offline, a surfaced Steam download) are not lifted by removing anything below the head. I found no reachable case where another removal leaves a startable entry idle.

### New state: `requeued`, `is_left_by_a_cancel`, `advance_after_removal`

No entry was found that can never start: `is_left_by_a_cancel` needs a cancelled run still in flight, and ends with it. The only cancelled download that started again is the double save failure in info 3.

### Do the new tests go red without their code?

Each mutation was applied to a copy of the merged code.

| Mutation | Tests failing |
| --- | --- |
| `actor.rs` back to 38287b0c6a | 9 |
| Settle ignores `requeued` | 6 |
| Enqueue does not note the new request | 8 |
| `may_start` ignores `is_left_by_a_cancel` | 1 |
| Advance after a head removal only | 1 |
| Needed redistributables not noted | 1 |
| `resume` does not note | 1 |
| Cancel, or removal, does not clear `requeued` | 1 each |
| Index read before the DLC removal | 1 |
| No `queued` tile after the cancelled run | 3 |
| `resume_entry` does not note | 0 |
| Settle clears `current` even when queued again | 0 |
| `"steam"` arm of `game_info` removed | 1 (`a_steam_games_library_entry_is_found_by_its_app_id`) |
| Resume button removed, or sends no name | 1 each (`waitingRow.test.tsx`) |
| `confirmRemove` not used | 1 (`waitingRow.test.tsx`) |

### Remaining, all info

1. Two lines in `actor.rs` have no test: `queued_again` in `resume_entry`, and the `requeued.is_none()` guard in `settled`. A probe shows `resume_entry` behaves correctly. I found no visible effect of the guard.
2. New, needs two queue requests for one title before the first size lookup answers, with a cancel between the two answers: the second request is dropped. The request is noted at `enqueue` (`actor.rs`, ahead of the lookup), before the run it should apply to exists. At 38287b0c6a the download ran. I do not see a practical way to reach this from the UI.
3. Disclosed in the summary and reproduced: if the cancel and its retry both fail to save, the entry starts again on the next queue event. From reading the old code, this predates the gap fix.
4. New, needs a failed save: if the re-queue after a cancel cannot be saved, the tile stays `queued` for a download that is not in the queue. At 38287b0c6a it was sent `done`.
5. Removing a started, paused update row still shows the "Cancel update?" text that says it is downloading (`src/frontend/helpers/library.ts:143-160`).
6. Read from code, not reproduced: the X on a "Canceled" history row also calls `removeFromDMQueue` for that app, so it would cancel a new download of the same title. The row's behaviour predates this item.

### Advisory (new scope, unevidenced)

None.

### Checks run

| Check | Result |
| --- | --- |
| `cargo test --locked -p gamelib-downloads -p gamelib-gog`, run at the same time as Jest | exit 0; 734 passed, 0 failed; 100 queue regressions |
| Jest `status.test.ts` and `waitingRow.test.tsx` | exit 0; 27/27 |
| Shell tests `downloads_ native_router ipc_contract`, on a copy | 232 passed, 0 failed |
| Probe and mutation runs, on copies under `/tmp` | as above |

Private build directories under `/tmp`, removed afterwards. Not run: the full shell suite (the Steam title test now installs a process-wide library owner, and I did not run it beside every other shell test), the full Jest run, `check:ipc-contract`, codecheck, lint, clippy and fmt. The app was not launched. The live checks in the summary are all still owed.

---

## First pass (2026-12-27T02:59:42Z, main at 0b13671946)

Kept as the record. Its status, scores and findings are replaced by the re-verification above.

### Goal Achievement

#### Observable Truths

| # | Truth (short) | Status | Test that would fail if untrue |
| --- | --- | --- | --- |
| 1 | Pause starts the next; the paused one stays queued and marked | FAILED (one window) | `pause_settle_keeps_the_paused_download_and_starts_the_next`. None covers the failing window |
| 2 | Cancel or removal of a running or paused top download starts the next | VERIFIED | `a_cancel_or_a_removal_of_a_paused_download_moves_the_queue_on`, `cancel_running_head_then_next`, `removing_the_running_download_stops_it_and_keeps_its_files` |
| 3 | Any paused download resumes by its own button and waits its turn | VERIFIED | `a_resumed_download_waits_its_turn`, `resume_by_name_starts_at_once_when_nothing_runs`, the parse and send test at `downloads_dispatch.rs:1035` (not run here), `classifyWaitingRow` in `status.test.ts`. None covers the button's render or click |
| 4 | A leftover Steam download starts only when the user resumes it | VERIFIED | `nothing_but_its_own_resume_starts_a_deferred_steam_download`, `a_deferred_steam_download_stays_deferred_after_the_one_ahead_of_it_finishes`, `a_download_resumed_past_a_deferred_one_leaves_it_paused`, `a_new_download_goes_past_a_deferred_one`, `asking_for_a_deferred_title_by_hand_ends_the_deferral` |
| 5 | A paused redistributables entry holds its games only; never two entries | VERIFIED | `a_paused_redist_holds_the_game_that_needs_it_and_no_other`, `a_second_game_adds_to_the_queued_redist`, `a_dependency_added_while_the_redist_runs_is_installed_before_the_games`, `only_a_lookup_that_found_nothing_needed_lets_a_game_past_the_redist` |
| 6 | A lost connection holds the whole queue; online resumes without lifting a user pause | FAILED (same window) | `offline_edges`, `going_offline_before_a_paused_run_settles_holds_the_next_one`, `a_download_queued_offline_behind_a_paused_one_waits`, `a_user_pause_during_an_offline_hold_stays_after_the_connection_is_back`. None covers the failing window |
| 7 | A gogdl run that gives up and exits 0 is failed and records no install | VERIFIED | `a_reported_failure_with_exit_zero_installs_and_updates_nothing`, `a_reported_failure_is_a_whole_line_of_stderr`, `only_a_downloading_run_is_failed_by_what_it_printed` |
| 8 | Redistributables are queued only when one the game needs is not installed | VERIFIED | `covers_needs_isi_and_every_dependency_that_goes_into_the_folder`, `covers_counts_what_it_cannot_tell_as_missing`, `a_windows_gog_install_whose_dependencies_are_installed_gets_none` (shell, not run here) |
| 9 | Notifications name Steam games and never show an app id as title | VERIFIED | `the_queued_title_names_a_game_the_library_has_no_title_for`, `a_game_nobody_has_a_title_for_is_shown_as_a_game_and_logged_by_id`, `an_untitled_games_failure_dialog_and_kept_files_notice_show_no_app_id`, `a_steam_games_library_entry_is_found_by_its_app_id` (shell, not run here). None covers the `"steam"` match arm itself |

**Score:** 7/9

For truth 7, the two stderr lines and the logger format were checked against the public gogdl v1.3.0 source (`cli.py:31`, `task_executor.py:793`, `linux.py:97`). A fatal writer error makes `executor.run()` answer as cancelled, the managers return, and no manifest is written.

### Findings

#### 1. BLOCKER: a re-queued download is deleted by a pause or a lost connection

`src-tauri/crates/gamelib-downloads/src/actor.rs:1023-1046` (with `:1095` `unqueue` and `:1232` `mark_stopped`).

Sequence: cancel running `a`; press Install on `a` again while its cancelled run still unwinds (the start is queued behind it); pause, or lose the connection; the old run settles. `stop` is still `Cancelled`, so `held` is false, and `remove_from_queue(a, gog)` removes the new entry.

Run on throwaway copies of both commits:

| Case | 2105f7f5ce (before) | HEAD |
| --- | --- | --- |
| cancel, re-queue, pause, settle | queue `["a"]`, paused | queue `[]`, idle, history `a:abort` |
| cancel, re-queue, offline, settle, online | `a` runs | queue `[]`, nothing runs |

The window is only as long as a cancelled run takes to end, so it is narrow. The data lost is the queue entry, not files. A related form exists before this change and still does: with another download ahead, the old run's settle removes the re-queued entry with no pause at all. Both have one fix: a cancelled run's settle should record history and advance, but not call `remove_from_queue`.

If the narrow window is accepted instead, add an `overrides:` entry for truths 1 and 6.

#### 2. WARNING: cancelling or removing a paused redistributables entry below the head does not start its game

`src-tauri/crates/gamelib-downloads/src/actor.rs:1276` (cancel) and `:641` (remove) advance only when the removed entry was first.

Reproduced with both `Cancel` and `Remove`: queue `["c" (user paused), "gog-redist" (paused), "w"]`, nothing running. Removing the redistributables leaves `["c", "w"]`, state paused, nothing running. `w` is no longer held, has no Resume button because it is not marked paused, and waits until `c` is resumed or something else is queued.

No numbered must-have states this case (truth 2 says "at the top"), but the plan's queue rule says games behind a removed entry start without it, and the plan's own wording of `cancel` produced the gap. Fix: advance after any removal when nothing is in flight.

#### 3. WARNING: two pieces of wiring have no test

- `src-tauri/src/downloads_host.rs:155`: removing the `"steam"` arm of `game_info` leaves every test green; the test calls `steam_library_info` directly. This arm is the fix for the notification todo.
- `src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx:341-347`: the Resume button and `confirmRemove` (`:179`) have no render test. The summary says so for the button.

#### 4. Info

- `actor.rs:1245` takes the entry's index before `:1252` removes DLC entries, so `:1276` can test a stale index. Read from code only, not reproduced; it needs a DLC entry queued ahead of its base game.
- Removing a started, paused update row shows the existing "Cancel update?" text, which says the game is currently downloading (`library.ts:143-160`).

### Traced and holding

Pause then resume before the abort settles; pause then cancel before it settles; cancel of a paused download behind a running one; restart with a paused head, in either order; restart with a deferred Steam head, and resume of another entry past it; a failed redistributables lookup (no mark, so held behind a paused entry); a second game while the redistributables are paused or running; a paused title queued again (keeps pause and `startTime`); offline with every entry paused, then a new download.

### Required Artifacts and Key Links

All 5 artifacts exist and are substantive (`verify.artifacts`: 5/5).

`verify.key-links` reported 0/5 because each `to` path is not written literally in its source file. By hand, all 5 are wired:

| Link | Evidence |
| --- | --- |
| Row button to `parse_resume` | `index.tsx:343`, `native_router.rs:1759` |
| Dispatch to `Command::ResumeEntry` | `downloads_dispatch.rs:445` |
| A paused run's settle calls `advance` | `actor.rs:1026-1027` |
| Host asks `redist::covers` | `downloads_host.rs`, `gog_redist_element` |
| One title function | `run.rs:47-62`, `notify.rs:12-30`, `actor.rs` `delete_cancelled` |

### Checks Run

| Check | Result |
| --- | --- |
| `cargo test --locked -p gamelib-downloads -p gamelib-gog` (private target) | exit 0; 685 passed, 0 failed; 82 queue regressions |
| Jest `status.test.ts` | exit 0; 22/22 |
| `git diff --quiet ac268dd1d9` on downloads and gog fixtures | exit 0, unchanged |
| Debt markers (`TBD`, `FIXME`, `XXX`) in changed files | none |
| Probe tests for findings 1 and 2, on copies under `/tmp`, removed afterwards | reproduced as above |

Not run or not confirmed: the shell crate tests, `check:ipc-contract`, `codecheck`, lint, clippy, fmt, the full Jest run, and the summary's "seen failing before the fix" claim. The app was not launched.

### Deviations Recorded in the Summary

| # | Deviation | Judgement |
| --- | --- | --- |
| 1 | `golden_queue.rs` changed | Acceptable. The test asserted the old pause rule; no fixture changed |
| 2 | A lookup with no install info is an error | Acceptable and needed. Without it a failed lookup would mark the game `needsNoRedist` |
| 3 | `RedistDepot.installer_path` | Acceptable |
| 4 | A run is marked stopped by app and runner | Acceptable |
| 5 | `Remove` takes the cancel path for a run in flight | Acceptable and needed |
| 6 | History strips `needsNoRedist` | Acceptable |
| 7 | Malformed resume payload is `invalid_type` | Acceptable |
| 8 | Two tests renamed | Acceptable |
| 9 | `ipc_contract.rs` unchanged | Acceptable; `check:ipc-contract` not re-run here |

### Todos

The summary keeps `2026-12-25-resumed-gog-download-listed-finished-with-nothing-installed.md` open, and the file is still in `.planning/todos/pending/`. That is correct: the code defect is fixed, but no log shows that it caused the 11:35:53 run. The other two todos are also still pending, left for the batch to close.

### Owed Live Checks (planned follow-up)

The Windows, macOS and Linux checks listed in the summary are all still owed. None was run. They do not affect this status.

### Gaps Summary

One root cause fails truths 1 and 6: the settle of a cancelled run removes whatever is queued under the same app and runner, and the new pause and offline handling now reaches that path where it used to stop. Finding 2 is a small gap in the same file and is worth closing in the same change.

---

_Verified: 2026-12-27T02:59:42Z_
_Verifier: Claude (gsd-verifier)_
