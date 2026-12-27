---
phase: quick-261227-hqh
verified: 2026-12-27T05:15:01Z
status: passed
score: 7/7 must-haves verified
covered_files:
  - .planning/quick/261227-hqh-silent-failures-fix-three-todos-in-planning-todos-pending-re/261227-hqh-PLAN.md
  - .planning/quick/261227-hqh-silent-failures-fix-three-todos-in-planning-todos-pending-re/261227-hqh-SUMMARY.md
  - meta/__tests__/genI18nGateScope.test.ts
  - meta/i18nCatalogPresenceBaseline.json
  - meta/i18nForkTouchedFiles.json
  - meta/i18nGateScope.json
  - public/locales/en/gamelib.json
  - src-tauri/crates/gamelib-app/src/repair.rs
  - src-tauri/crates/gamelib-app/tests/fixtures/golden/repair/deltas.json
  - src-tauri/crates/gamelib-app/tests/golden_repair.rs
  - src-tauri/crates/gamelib-wine/src/manager/install.rs
  - src-tauri/src/game_control_native.rs
  - src-tauri/src/wine_dispatch.rs
  - src/common/types.ts
  - src/common/types/ipc/ipcSchemaSnapshot.json
  - src/common/types/ipc/native.ts
  - src/common/types/ipc/nativeChannels.json
  - src/frontend/components/UI/ActionOutcomeNotice/__tests__/ActionOutcomeNotice.test.tsx
  - src/frontend/components/UI/ActionOutcomeNotice/index.scss
  - src/frontend/components/UI/ActionOutcomeNotice/index.tsx
  - src/frontend/components/UI/NoticeStack/__tests__/NoticeStack.test.tsx
  - src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts
  - src/frontend/components/UI/NoticeStack/index.scss
  - src/frontend/components/UI/NoticeStack/index.tsx
  - src/frontend/components/UI/SteamEngineLaunchNotice/__tests__/launchNoticeThemeTokens.test.ts
  - src/frontend/helpers/library.ts
  - src/frontend/screens/Game/GameContext.tsx
  - src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx
  - src/frontend/screens/Game/GamePage/components/DownloadSizeInfo.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/SizeRow.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx
  - src/frontend/screens/Game/GamePage/index.tsx
  - src/frontend/screens/Game/ModifyInstallModal/GOG/index.tsx
  - src/frontend/screens/Game/ModifyInstallModal/__tests__/modifyInstallInfoFailed.test.tsx
  - src/frontend/screens/Game/ModifyInstallModal/index.tsx
  - src/frontend/screens/WineManager/components/WineItem/__tests__/wineItemInstallFailed.test.tsx
  - src/frontend/screens/WineManager/components/WineItem/index.tsx
  - src/frontend/state/ActionOutcomeNotice.ts
  - src/frontend/state/__tests__/ActionOutcomeNotice.test.ts
  - src/frontend/types.ts
covered_digest: "v4:sha256:b8b556c7d78c8c06e8095633e729d54f33f33c82cbdd6bf0a85fac33687b064c"
behavior_unverified: 0
overrides_applied: 0
---

# Quick 261227-hqh: Silent failures, verification report

**Goal:** fix three todos (game page replaced while a game runs; Verify ends without feedback; failed Wine install gives no message), with regression tests.
**Status:** passed, with 3 warnings for the developer to accept or follow up.
**Re-verification:** No.

## Observable truths

| # | Truth | Status | Tests that fail if it is untrue |
|---|-------|--------|---------------------------------|
| 1 | Verify says how it ended for all four stores, also after leaving the page; a failure with the page open shows inline, never both | VERIFIED | `installTabRows.test.tsx` "how a Verify ended" (one notice per outcome, inline with no notice, notice once the row is gone or shows another game); `ActionOutcomeNotice.test.tsx` (texts); `NoticeStack.test.tsx` (mounted). Channel answer: `game_control_native_the_channel_answers_how_the_verify_ended` (read, not run here) |
| 2 | Epic, GOG, Amazon: verified, repaired or finished only on evidence in the helper's output; otherwise a text that says so | VERIFIED (limits: W1, I1) | `repair.rs` tests `repair_every_refusal_and_failure_row_says_so_and_quotes_nothing`, `repair_output_that_says_nothing_is_never_finished`, `repair_epic_damaged_files_are_counted_only_once_the_download_ended`, `repair_amazon_finishes_unless_it_refused_first`, `repair_a_store_already_at_work_on_the_game_is_busy`. No test can cover W1: nile prints nothing |
| 3 | Steam keeps its own answer, a refusal reads failed with Steam's reason logged; offline and hand-off say so | VERIFIED (see W2) | `repair_steam_keeps_its_own_answer`, `repair_offline_says_offline_and_reaches_nothing`, golden `steam-native--throws` and `steam-bridge--throws` (both record the reason line) |
| 4 | A stopped Verify shows no notice | VERIFIED | `installTabRows` "pushes nothing for a Verify the user stopped"; `ActionOutcomeNotice.test.ts` "queues nothing for a Verify the user stopped" |
| 5 | A failed Wine or Proton install shows a notice with a true reason; the row reads Installation Failed with Install | VERIFIED (row mark is lost on remount, W3) | `install.rs` `every_category_word_names_its_step`, `a_file_that_cannot_be_written_is_the_files_step_never_the_download`, `a_network_status_or_header_failure_is_the_download_step`; `wineItemInstallFailed.test.tsx`; `a_download_that_is_no_archive_answers_the_unpack_step_through_the_arm` (read, not run here) |
| 6 | The game page survives a failed install-details read; only the parts that need them say so, with Retry | VERIFIED | `gamePageInstallInfoOnce.test.tsx` "keeps the page of a running game...", "says both sizes are unknown with Retry..."; `modifyInstallInfoFailed.test.tsx` |
| 7 | One failed read writes one error line from the page | VERIFIED | same running-game test ("with one error line"); the settings-error test fails when the per-render log is put back (mutation run) |

## Artifacts and key links

`verify.artifacts` 6/6, `verify.key-links` 5/5. Read and traced: the report goes from `repair` through `repair_channel` to `VersionRow`, the store and `AppNoticeStack`; `FailedStep` goes from the crate through `install_answer` to `WineItem`; `installInfoFailed` and `retryInstallInfo` reach `DownloadSizeInfo`, `SizeRow` and the Modify dialog. `repair` and `installWineVersion` each have one renderer call site.

No plan prohibitions. No debt markers in added lines. Requirement QUICK-261227-hqh is met.

## Warnings

**W1. Amazon reads "Finished Repairing" when a repair failed.** `src-tauri/crates/gamelib-app/src/repair.rs:332-356`. nile 1.2.0 submits each file to a thread pool and only tests `thread.done()`, so a worker that raises is dropped and `Download complete` still prints. A connection lost mid-repair, a write error or a locked file therefore shows as a success with the green check. The same applies to a file that cannot be read for hashing, so the plan's "every file was checked" is also not guaranteed. The plan and SUMMARY disclose the failed-download half only. GameLib cannot see this in the output; the choice is a weaker Amazon text, a patched nile, or accepting it. I found no todo for it.

**W2. A partly checked Steam bridge Verify reads as a success.** `src-tauri/crates/gamelib-steambridge/src/maintenance/verify.rs:402` answers `repaired: null` when a depot was skipped and nothing was repaired; `repair.rs:377` maps that to `finished` ("Finished Repairing", success tone). With a repair plus a skipped depot it reads "Repaired damaged files". The mapping is older than this item and the plan keeps it "as today", but it is now shown in the app.

**W3. The "Installation Failed" mark does not survive leaving the row.** `src/frontend/screens/WineManager/components/WineItem/index.tsx:38,118`. The flag is component state, as the plan's action text asked. A throwaway test showed "Installation Failed" before unmount and "100 B" after remount. Leaving the Wine Manager during a long download, switching repo tab or filtering the list loses it. The notice still appears and the row still offers Install.

## Info

- **I1.** GOG Linux `finished` is read from `[LINUX] INFO: Verifying files` (`repair.rs:325`), which gogdl prints before the check starts; GOG `repaired` from `Found N broken files` (`repair.rs:318`), printed before the download. gogdl has no end line. I traced no exit-0 path after these lines that leaves the work undone other than `Task writer failed`, which ranks first. The claim therefore rests on gogdl's exit status.
- **I2.** A long GOG repair can push `Found N` out of the 512 KiB window through progress lines and end as `unconfirmed` (by my estimate from the line formats, some 20 minutes of downloading or more; not measured). The SUMMARY records this limit for Epic only. Truncation cannot produce a false success: the verdict line always precedes the failure lines.
- **I3.** The stale-answer guards have no test: removing them in `GamePage/index.tsx:331,350` or `ModifyInstallModal/GOG/index.tsx:161` leaves the suites green. The code is correct, and the page is keyed by runner and app name (`GamePageGate`).
- **I4.** `launchNoticeThemeTokens.test.ts` still pins the shared rules to theme tokens. A notice that sets `--notice-icon-color` on its own root passes both notice gates, so "every other notice keeps the accent" is not enforced. A per-notice selector override was not caught before either.
- **I5.** A failed game-settings read still replaces the whole page, and `hasError` is never reset (`GamePage/index.tsx:387-390`). Older than this item and outside the todo.
- **I6.** In the GOG Modify form a failed read for another branch keeps the previous form with no message. Offline, the Modify dialog still spins. Both were so before.
- **I7.** Console mode does not mount `AppNoticeStack`, so a notice waits until the user leaves it. A sixth unacknowledged outcome drops the oldest, by design.

## Paths traced for "ends with no message"

| Case | Verify | Wine or Proton install |
|------|--------|------------------------|
| Page left | notice | notice (row mark lost, W3) |
| Rejected call | inline, or notice if the row is gone | notice, "Details are in the log." |
| Second press | button inert while busy; a store refusal reads busy | row shows Abort while downloading |
| Stop or update-question abort | silent, by design | silent, by design |
| Offline | "You're offline" | download-step notice |

A helper that hangs (gogdl retries failed chunks without limit) has not ended, so the button keeps pulsing until stopped.

Game page: Retry has no loop (failure is cleared on press, one request per press, the older answer is dropped). Notices: each has a dismiss button in the renderer stack and navigation stays available while the store embed is hidden, so I found no trap.

## Recorded deviations

1. `NoticeStack/index.scss` variable: sound, default unchanged.
2. Theme gate edit: acceptable, see I4.
3. Split on CR and LF: sound; CRLF cases behave.
4. Stricter Amazon "Download complete": sound, matches nile's line.
5. `busy` derived in the golden replay: test only, suite passes.
6. Remove clears the failed mark: sound, tested.
7. Temporary commit and soft reset: no trace in history.
8. "At most one line per read": still catches a render log (mutation run).
9. Mixed attribution lines: no effect on behaviour.

The SUMMARY keeps the game-page todo open, and the todo file is still in `pending/`. All three todo files are there. A pending todo titled for the failed-write case exists (`2026-12-27-an-install-or-update-that-failed-to-write-can-end-as-finished.md`); I did not read it.

## Behavioral checks run

| Check | Result |
|-------|--------|
| `cargo test --locked -p gamelib-app -p gamelib-wine --features gamelib-wine/testing` | exit 0; 599 passed, 0 failed |
| jest, the files named in the plan | exit 0; 12 suites, 212 passed, 1 skipped |
| Output readers copied from `repair.rs`, fed edge cases | as described in W1 and I1; CRLF and write-failure ranking correct |
| Mutation and remount runs in a copy under `/tmp` | as described in truth 7, W3, I3, I4 |

Helper sources read (never run): legendary 0.21.0, heroic-gogdl v1.3.0, nile v1.2.0.

Not run here: `gamelib-shell` tests (which hold the two channel tests), clippy, fmt, codecheck, lint, the whole jest suite. The SUMMARY's figures for these are unconfirmed. No probe scripts apply.

## Owed live checks (operator)

These are listed by the plan and do not change the status. The app was not launched.

1. Windows: play a GOG game and open its page while it runs; the page stays.
2. Windows, Epic: Verify an intact and a damaged game, also after leaving the page.
3. Windows: GOG Verify with a damaged file; Amazon Verify, and with less free space than the game's size.
4. Windows: Epic Verify during another Epic download.
5. macOS: Epic Verify; Steam Verify over the bridge and native.
6. macOS: notice visible with a store page open, frameless on and off.
7. macOS: Verify while offline.
8. Linux: a Proton install that is cut off or cannot be unpacked; a full disk.
9. Steam Deck game mode, if at hand.

The root cause of the empty gogdl answer right after Play is still unknown and needs the Windows `gamelib.log`.

---

_Verifier: Claude (gsd-verifier)_
