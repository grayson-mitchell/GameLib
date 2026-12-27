---
phase: quick-261227-hqh
plan: 01
type: execute
wave: 1
depends_on: []
autonomous: true
requirements: [QUICK-261227-hqh]
files_modified:
  - src-tauri/crates/gamelib-app/src/repair.rs
  - src-tauri/crates/gamelib-app/tests/golden_repair.rs
  - src-tauri/crates/gamelib-app/tests/fixtures/golden/repair/deltas.json
  - src-tauri/src/game_control_native.rs
  - src-tauri/crates/gamelib-wine/src/manager/install.rs
  - src-tauri/src/wine_dispatch.rs
  - src-tauri/src/ipc_contract.rs
  - src/common/types.ts
  - src/common/types/ipc/native.ts
  - src/common/types/ipc/nativeChannels.json
  - src/common/types/ipc/ipcSchemaSnapshot.json
  - src/frontend/helpers/library.ts
  - src/frontend/types.ts
  - src/frontend/state/ActionOutcomeNotice.ts
  - src/frontend/state/__tests__/ActionOutcomeNotice.test.ts
  - src/frontend/components/UI/ActionOutcomeNotice/index.tsx
  - src/frontend/components/UI/ActionOutcomeNotice/index.scss
  - src/frontend/components/UI/ActionOutcomeNotice/__tests__/ActionOutcomeNotice.test.tsx
  - src/frontend/components/UI/NoticeStack/index.tsx
  - src/frontend/components/UI/NoticeStack/__tests__/NoticeStack.test.tsx
  - src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts
  - src/frontend/screens/Game/GameContext.tsx
  - src/frontend/screens/Game/GamePage/index.tsx
  - src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx
  - src/frontend/screens/Game/GamePage/components/DownloadSizeInfo.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/SizeRow.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx
  - src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx
  - src/frontend/screens/Game/ModifyInstallModal/index.tsx
  - src/frontend/screens/Game/ModifyInstallModal/GOG/index.tsx
  - src/frontend/screens/Game/ModifyInstallModal/__tests__/modifyInstallInfoFailed.test.tsx
  - src/frontend/screens/WineManager/components/WineItem/index.tsx
  - src/frontend/screens/WineManager/components/WineItem/__tests__/wineItemInstallFailed.test.tsx
  - public/locales/en/gamelib.json
  - meta/i18nCatalogPresenceBaseline.json
  - meta/i18nForkTouchedFiles.json
  - meta/i18nGateScope.json
  - meta/__tests__/genI18nGateScope.test.ts
files_deleted: []
must_haves:
  truths:
    - "When Verify ends, GameLib says so in the app for Epic, GOG, Amazon and Steam. A notice names the game and how it ended (all files verified, damaged files repaired with the count where the store tells it, finished, failed), also when the user has left the game page; a failure while that page is open shows in its Version row with Retry instead, never in both"
    - "For Epic, GOG and Amazon, Verify says verified, repaired or finished only when the store's output shows that the check ran to its end. A store that refused, that is busy with another task, or that gave no such output gets a text that says so"
    - "Steam keeps its own answer: a refusal there, a busy one included, reads as failed, with Steam's own reason in the log. Offline and a check handed to Steam each say so"
    - "A Verify the user stopped shows no notice"
    - "A Wine or Proton version that fails to install shows a notice naming the version and a reason that is true for the cause (a full disk or a missing download link never reads as a connection problem), and its row reads Installation Failed with the Install button, never installed"
    - "The game page stays usable when a store's install details cannot be read: it is never replaced by the error page, a running game keeps its controls, and only the parts that need those details say so, with Retry"
    - "One failed read of the install details writes one error line from the page, not one per render"
  artifacts:
    - path: "src-tauri/crates/gamelib-app/src/repair.rs"
      provides: "RepairReport and the readers of the store helpers' output"
      contains: "RepairReport"
    - path: "src/frontend/state/ActionOutcomeNotice.ts"
      provides: "The queue of outcome notices, with pushVerifyOutcome and pushWineInstallFailure"
      exports: ["useActionOutcomeNotice", "pushVerifyOutcome", "pushWineInstallFailure"]
    - path: "src/frontend/components/UI/ActionOutcomeNotice/index.tsx"
      provides: "The outcome notice, a slot of the existing NoticeStack"
    - path: "src-tauri/crates/gamelib-wine/src/manager/install.rs"
      provides: "Outcome::Error carrying the step that failed"
      contains: "FailedStep"
    - path: "src/frontend/screens/Game/ModifyInstallModal/__tests__/modifyInstallInfoFailed.test.tsx"
      provides: "Regression test: the Modify dialog says the read failed instead of spinning"
    - path: "src/frontend/screens/WineManager/components/WineItem/__tests__/wineItemInstallFailed.test.tsx"
      provides: "Regression test: a failed Wine install is announced"
  key_links:
    - from: "src-tauri/src/game_control_native.rs"
      to: "src-tauri/crates/gamelib-app/src/repair.rs"
      via: "repair_channel answers the RepairReport as JSON instead of null"
      pattern: "RepairReport"
    - from: "src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx"
      to: "src/frontend/state/ActionOutcomeNotice.ts"
      via: "pushVerifyOutcome with the answer of repair"
      pattern: "pushVerifyOutcome"
    - from: "src/frontend/screens/WineManager/components/WineItem/index.tsx"
      to: "src/frontend/state/ActionOutcomeNotice.ts"
      via: "pushWineInstallFailure with the answer of installWineVersion"
      pattern: "pushWineInstallFailure"
    - from: "src/frontend/components/UI/NoticeStack/index.tsx"
      to: "src/frontend/components/UI/ActionOutcomeNotice/index.tsx"
      via: "mounted in AppNoticeStack"
      pattern: "ActionOutcomeNotice"
    - from: "src/frontend/screens/Game/GamePage/index.tsx"
      to: "src/frontend/screens/Game/GamePage/components/DownloadSizeInfo.tsx"
      via: "GameContext installInfoFailed and retryInstallInfo"
      pattern: "installInfoFailed"
---

<objective>
Fix three failures that GameLib keeps to itself, or answers with a dead page. All three todos were read against the code at HEAD
`ac268dd1d9`; none is already fixed.

1. `2026-12-25-verify-and-repair-ends-without-any-feedback.md`
2. `2026-12-25-failed-wine-version-install-gives-no-message.md`
3. `2026-12-25-game-page-replaced-by-cannot-get-game-info-while-a-game-runs.md`

Purpose: the user learns in the app how a check or an install ended, and one failed read never takes the game page away.
Output: one outcome notice in the existing notice stack, fed by Verify and by the Wine Manager; a game page and a Modify dialog that
survive a failed read of the install details; regression tests for each.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-25-verify-and-repair-ends-without-any-feedback.md
@.planning/todos/pending/2026-12-25-failed-wine-version-install-gives-no-message.md
@.planning/todos/pending/2026-12-25-game-page-replaced-by-cannot-get-game-info-while-a-game-runs.md

Paths are relative to the checkout root, and every command assumes that as the working directory. Read the named line ranges, not whole
files. Line numbers are of main at `559cb7b96e`. The executor forks after Phase 99 closes, so find a place by the function name first if a
line has moved.

Phase 99 WR-01 (`0a977b4258`) changes nothing here but line numbers in `wine_dispatch.rs` (five lines down) and one more key in the English
catalogue and its presence baseline. Its update question already covers a running repair and a Wine install; answering Yes ends them as an
abort, which shows no notice in this plan.

## Causes, confirmed in the code

**Verify says nothing.** `repair()` in `src-tauri/crates/gamelib-app/src/repair.rs:208-276` reports its end only through `ports.notify`
(an OS notification) and a log line, and returns nothing. `repair_channel` in `src-tauri/src/game_control_native.rs:235-246` then answers
null, `native.ts:315` types it `Promise<void>`, and `VersionRow.tsx:56-57` can show only a rejection. OS notifications are skipped in Steam
Deck game mode and can be suppressed by the system, so nothing is left. This is the same for every store. Three more faults on that path:

- Epic, GOG and Amazon answers are plain `ExecResult`s without a `repaired` field, so `ended()` (:141-153) gives `Finished(None)` and even
  the OS notification is always the generic "Finished Repairing". The existing texts "All files verified" and "Repaired damaged files" are
  reachable only for the Steam bridge.
- Every answer without an `error` is reported as finished, also when the check never ran: GOG answers `stderr: "Unable to repair game, no
  credentials"` or `"Unable to repair game, it is not installed"` (`src-tauri/crates/gamelib-gog/src/game/repair.rs:29-33, 66-76`), and all
  three helpers exit 0 after several refusals and failures (next section). Epic Verify during another Epic download is one of them.
- Offline, `repair()` logs a warning and returns (:211-219). The Verify button is not gated on connectivity, so a press does nothing visible.

**A failed Wine install says nothing.** `src-tauri/crates/gamelib-wine/src/manager/install.rs:520-530` logs `Installation of {version}
failed: {why}` and returns `Outcome::Error` with `why` dropped; `install()` (:609-615) sends only the OS notification. `install_channel` in
`src-tauri/src/wine_dispatch.rs:475-489` drops the `Outcome` too and answers null, so the invoke resolves and the `.catch` in
`WineItem/index.tsx:57-80` never runs. The closing `idle` progress puts the row back to Install with no word about it.

**The game page is replaced.** `src/frontend/screens/Game/GamePage/index.tsx:332-334` throws when `getInstallInfo` answers null, the
`.catch` at :345-350 sets `hasError`, and :489-500 returns `<ErrorComponent>` instead of the page. `hasError` is never reset, so "Refresh
library" cannot clear it. The render itself also logs `hasError.message` (:489-494), once per render: that is the "five more of the same
error" in the todo, not five more reads. Quick 261220-gss (ask once) is in the reporting version and does not cure this. The null comes from
`src-tauri/crates/gamelib-gog/src/library/install_info.rs:266-286`, which answers None when gogdl prints nothing; why it printed nothing
right after Play needs the Windows `gamelib.log` (see Follow-ups). The page must survive either way.

## What the pinned helpers print when they exit 0

Read in the source of the releases pinned in `meta/releaseTags.ts`: legendary 0.21.0 (`cli.py` `install_game` and `verify_game`,
`downloader/mp/manager.py`), gogdl v1.3.0 (`dl/managers/` `v1.py`, `v2.py`, `linux.py`, `task_executor.py`) and nile v1.2.0 (`cli.py`,
`downloading/manager.py`, `worker.py`). On stderr unless marked stdout. Every line below can come with exit 0. The first row that matches
decides, so within a store the order counts.

| Store | Line, from its start | Outcome |
| ----- | -------------------- | ------- |
| Epic | `[cli] CRITICAL: Failed to acquire installed data lock` | busy: another Epic install, update, import or move holds legendary's lock; nothing ran |
| Epic | `[cli] ERROR: The selected title has to be installed via a third-party store` | failed |
| Epic | `[cli] ERROR: Game "` with `is not installed!` at the end | failed |
| Epic | `[cli] ERROR: To repair a game with a missing manifest` | failed |
| Epic | `[cli] INFO: Installation failed after ` | failed: the downloader raised |
| Epic | `[DLManager] CRITICAL: Writing for ` with ` failed!` at the end | failed: a file could not be written (a full disk too); legendary goes on and still exits 0 |
| Epic | `[cli] ERROR: Verification failed, {n} file(s) corrupted, {m} file(s) are missing.` and later `[DLManager] INFO: All done! Download manager quitting...` | repaired, n + m files. Ranks above clean, also when a clean line comes later in the output |
| Epic | the same `Verification failed` line without the second one | unconfirmed. Ranks above clean too |
| Epic | `[cli] INFO: Verification finished successfully.` | clean |
| Epic | `[cli] INFO: Using existing repair file`, `[cli] ERROR: Install path "` with none of the lines above | unconfirmed: this run checked nothing and went straight to downloading |
| GOG | `Unable to repair game, ` | failed: GameLib's own GOG crate, gogdl did not run |
| GOG | `[LINUX] ERROR: Could not fetch game data` | failed: gogdl then checks an empty list and prints "All files look good" |
| GOG | `[TASK_EXEC] CRITICAL: Task writer failed` | failed: a file could not be written (a full disk too) |
| GOG | stdout `Total files 0`; `[V1] INFO: Nothing to do`, `[V2] INFO: Nothing to do` | unconfirmed: there was nothing to check |
| GOG | `[V1] `, `[V2] ` or `[LINUX] ` with `INFO: All files look good` | clean |
| GOG | `[V1] ` or `[V2] ` with `INFO: Found {n} broken files` | repaired, n files. gogdl prints no end line; the writer line above is its only exit 0 failure after this one |
| GOG | `[LINUX] INFO: Verifying files` | finished: files were repaired, but a Linux build gives no count |
| Amazon | `ERROR [CLI]:` with `Couldn't find what you are looking for` | failed |
| Amazon | `ERROR [DOWNLOAD]:` with `Unable to load manifest` | failed |
| Amazon | `ERROR [DOWNLOAD]:` with `Not enough space available` | failed: nile wants free space for the whole game, also when no file is damaged |
| Amazon | stdout `Checksum error for ` | failed: a replaced file is still wrong |
| Amazon | `INFO [CLI]:` with `Download complete` | finished. nile prints it after the refusals above too, so they come first |
| each | anything else | unconfirmed |

nile puts a tab after its marker (`INFO [CLI]:\t Download complete`). Free space found missing beforehand is not in the table for Epic and
GOG, because there it is a non-zero exit (legendary 1, gogdl 2) and so an `error` already.

**Epic games with DLC: the command stays `repair <app> -y --skip-sdl`.** legendary installs or repairs a game's DLC in one place only
(`cli.py:1093-1120`), under `if not args.no_install`. For `repair` without `--repair-and-update`, which GameLib never passes, `cli.py:861`
sets `no_install` to true, so that place is never reached, with or without `--skip-dlcs`. One Verify therefore prints one summary, for the
game itself. The other side of it: a Verify of the base game has never checked its installed DLC, and this plan does not change that.

**A repair file left behind by an earlier run clears by itself; no remedy is needed.** An aborted or failed Epic repair leaves
`<app>.repair`. The next run logs "Using existing repair file", skips the check, downloads what the file marks as bad and then removes the
file: at `cli.py:1013-1019` when nothing is left to download, otherwise in the downloader (`manager.py:807-810`) or at `cli.py:1137-1143`.
That one run is unconfirmed, and the next Verify checks every file. The file stays only while the repair itself keeps ending in an error,
and those runs read as failed. The unconfirmed text therefore asks the user to verify again.

Limits: nile never says whether it repaired anything and drops the error of a file it could not download, so for Amazon "Finished
Repairing" means that every file was checked. `ExecResult` keeps the last 512 KB per stream, so a very long Epic repair can lose its summary
line; that is unconfirmed, never a guess. Recorded real output:
`src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/repair-capture-title/chunks.json` (Epic, clean), `install-capture-title`
beside it (the "All done!" line) and `src-tauri/crates/gamelib-gog/tests/fixtures/transcripts/repair-capture-title/chunks.json` (GOG,
"Found 1 broken files").

## Contracts between the tasks

`VerifyResult` (new, `src/common/types.ts`): `outcome` is one of `clean`, `repaired`, `finished`, `unconfirmed`, `failed`, `busy`,
`handedOffToSteam`, `stopped`, `offline`; optional `files: number`, present only with `repaired` when the store gave a count.

`WineInstallResult` (new, `src/common/types.ts`): `outcome` is one of `success`, `abort`, `error`; optional `step`, one of `download`,
`noLink`, `checksum`, `unpack`, `files`, `other`, present only with `error`.

`ActionOutcomeNotice.ts` (new store): entries are a union on `kind`: `verify` (title, outcome, files) and `wineInstall` (version, step).
Exports `useActionOutcomeNotice` (`notices`, `push`, `dismiss(id)`, capped at 5), `pushVerifyOutcome(title, result)` and
`pushWineInstallFailure(version, step?)`. Both kinds and both helpers are written in Task 1, so Task 2 only calls.

## The mechanism to reuse

One bottom-right `NoticeStack`; no second toast system, no dialog. The model for the store is `src/frontend/state/RemovalRefusedNotice.ts`,
for the component `src/frontend/components/UI/RemovalRefusedNotice/` (`renderNoticeSlot`, `useNoticePhaseFallback`,
`useSuppressStoreEmbedWhile`, `.noticeStack*` classes, `role="alert"`, dismissed by hand). It stays until dismissed, successes too: a Verify
can run for a long time and the user may be away. Style rules: `Skill("sketch-findings-gamelib")`,
`references/notices-and-toasts.md`. Inline failures use the existing `RowFailure` (`InstallTab/SwitchRow.tsx`) and `FactRow`'s `failure`.

How many messages one press gives, on purpose:

- **OS notification beside the notice: intended.** A Verify or a Wine install can run for a long time while GameLib is in the background, so
  the existing OS notifications stay. The notice is for the user in the app, and for Steam Deck game mode, where there are none.
- **One message from us in the app, never two.** A failed Verify shows inline while its row is on screen, and as a notice only when the user
  has left the page.
- **The store runner's error modal** (`src-tauri/crates/gamelib-launch/src/runner/error_handler.rs`) can still open first for a failed run.
  That is accepted: it opens only for an Epic Python traceback, for expired credentials, and as the question about a deleted game folder. It
  gives the cause and never says that Verify failed; the row or the notice says that, and the row offers Retry. An ordinary failed Epic or
  GOG run opens no modal.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Verify says how it ended, from the store helper to a notice, for every store</name>
  <files>src-tauri/crates/gamelib-app/src/repair.rs, src-tauri/crates/gamelib-app/tests/golden_repair.rs, src-tauri/crates/gamelib-app/tests/fixtures/golden/repair/deltas.json, src-tauri/src/game_control_native.rs, src-tauri/src/ipc_contract.rs, src/common/types.ts, src/common/types/ipc/native.ts, src/common/types/ipc/nativeChannels.json, src/common/types/ipc/ipcSchemaSnapshot.json, src/frontend/helpers/library.ts, src/frontend/state/ActionOutcomeNotice.ts, src/frontend/state/__tests__/ActionOutcomeNotice.test.ts, src/frontend/components/UI/ActionOutcomeNotice/index.tsx, src/frontend/components/UI/ActionOutcomeNotice/index.scss, src/frontend/components/UI/ActionOutcomeNotice/__tests__/ActionOutcomeNotice.test.tsx, src/frontend/components/UI/NoticeStack/index.tsx, src/frontend/components/UI/NoticeStack/__tests__/NoticeStack.test.tsx, src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts, src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx, src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json, meta/i18nForkTouchedFiles.json, meta/i18nGateScope.json, meta/__tests__/genI18nGateScope.test.ts</files>
  <read_first>src-tauri/crates/gamelib-app/src/repair.rs:95-276; src-tauri/src/game_control_native.rs:120-330 and its repair tests; src/frontend/state/RemovalRefusedNotice.ts:1-45; src/frontend/components/UI/RemovalRefusedNotice/index.tsx:170-270 and index.scss; src/frontend/components/UI/NoticeStack/index.tsx; the SLOTS table of noticeStackStylesheetGate.test.ts; the repair block of installTabRows.test.tsx (around :287); the source gates on VersionRow in installTabSource.test.ts; meta/__tests__/genI18nGateScope.test.ts:755-770, 1625-1730</read_first>
  <precondition>node_modules/.bin/jest exists (else pnpm install), and build/renderer exists for the shell crate (else pnpm exec vite build)</precondition>
  <behavior>
    - Epic, recorded clean transcript: outcome `clean`, OS text "All files verified"
    - Epic, 2 corrupted and 1 missing, then the downloader's "All done!" line: `repaired`, files 3; the same with CRLF line ends; without "All done!": `unconfirmed`
    - Epic, "Verification failed", "All done!" and then a "Verification finished successfully." line in one output: `repaired` with the count, never `clean`; without "All done!": `unconfirmed`, never `clean`. (legendary 0.21.0 does not print both in one repair; the test pins the ranking.)
    - Epic, "Using existing repair file", then "All done!" or "Download size is 0", with no summary line: `unconfirmed`
    - GOG, recorded transcript: `repaired`, files 1; "All files look good": `clean`; a Linux run that repaired: `finished`
    - Amazon "Download complete": `finished`; the same after "Not enough space available": `failed`
    - Table test over every row: each refusal and failure is `failed`, OS text Failed, one error line that quotes no helper output. The lock line is `busy`. GOG Linux "Could not fetch game data" followed by "All files look good" is `failed`
    - Empty output, unknown output and output cut off before the summary: `unconfirmed` for Epic, GOG and Amazon, with the new OS text, never `finished`
    - Port errors `gog_repair:already-running` and `nile_repair:already-running`: `busy`
    - Steam bridge `repaired` true, false, absent: `repaired`, `clean`, `finished`, as today; handed off, aborted, `error`, port `Err` (the bridge's busy refusal is one): `handedOffToSteam`, `stopped`, `failed`, `failed`
    - Offline: `offline`, no status and no notification, warning line as today
    - A game title or path that holds the words of a table row, on an INFO line, changes no outcome
    - The channel answers the report as JSON; bad arguments are still rejected the same way
    - The notice: one text per outcome; count 1 and count 3; nothing for `stopped`; dismiss removes that one only; a sixth push drops the oldest
    - VersionRow on screen: every outcome but `failed` and `stopped` pushes one notice and leaves the row idle; `failed` and a rejection show the inline failure with Retry and push nothing. After it has unmounted: `failed` and a rejection push one notice
  </behavior>
  <action>
Write the failing tests first. Commit twice, at the contract boundary, so that the second half starts from a tested base:

- Commit 1, the Rust report, the shell and the contract: `repair.rs`, `golden_repair.rs`, `deltas.json`, `game_control_native.rs`, `ipc_contract.rs`, `src/common/types.ts`, `native.ts`, `nativeChannels.json`, `ipcSchemaSnapshot.json`, `src/frontend/helpers/library.ts`. The page keeps working without the second half, because it does not read the answer yet. Run the verify commands marked commit 1 first.
- Commit 2, everything else: the store, the component, NoticeStack, `VersionRow.tsx`, the catalogue and the i18n gates. Run the verify commands marked commit 2 first.

Rust, `repair.rs`. Add a serialisable `RepairReport` (camelCase; `outcome` enum with the words of `VerifyResult`; `files` as an optional u64, skipped when absent) and make `repair()` return it. Keep the order in `ended()`: handed off, aborted, error; then, for Epic, GOG and Amazon, one pure reader of the answer's `stderr` and `stdout`, chosen by runner, that follows the table in the context row by row. The safe default is the point of it: `clean`, `repaired` and `finished` come only from a row of the table, and no branch assumes success. Everything not in the table is `unconfirmed`. For Epic, evidence that files were damaged ranks above the clean line, wherever the two stand in the output. Steam's answer is GameLib's own, so without an error it keeps today's reading of `repaired`; its refusals, busy or running, arrive as a translated sentence and stay `failed`, so do not try to recognise one by its words. Sideload checks nothing, so it is `unconfirmed` (its page has no Verify button). Match per line from its start, at the helper's own marker, trimming a trailing carriage return; plain string operations, no regex dependency.

A GOG or Amazon port error that ends in the fixed word `:already-running` is `busy`. OS notifications: `failed` and `busy` use the existing FAILED text; `unconfirmed` gets a new `Text` with the key `gamelib:gamepage.installTab.verifyResult.unconfirmed` and the English text given below, and a warning log line in place of the finished one; REPAIRED and CLEAN now also serve Epic and GOG. Offline, handed off and stopped send none, as today. Each refusal logs one fixed text that names the store and the reason in our words and quotes no helper output; a port error's line stays as it is. Status and progress pushes stay as they are. Update the module comment.

Goldens: the recorded success answers hold only the word "verified", which is no evidence. Add a third departure to `deltas.json`, `a-store-answer-without-evidence-is-not-finished`, with its reason and its cases (expected: `gog--success`, `legendary--success`, `nile--success`, `notify-throws--success`, `sideload--noop`). In `golden_repair.rs` pick them by condition (not Steam, and the recording says finished without an answered error), derive the notification key and the log line for them, extend the key set, and assert the report per case. The recorded cases stay as they are.

Shell, `game_control_native.rs`. `repair_with` and `repair_channel` pass the report through and answer it as JSON; correct the comment that says a failed verify only notifies and resolves. Add `VerifyResult` to `src/common/types.ts`, change `repair` in `native.ts` and the `returns` text of `repair` in `nativeChannels.json`, then run `pnpm gen:ipc-contract`. `repair` in `src/frontend/helpers/library.ts:174` returns the result.

Frontend. Write the store and the component of the context section, both kinds, modelled on RemovalRefused. The title is the game title. Body texts, reusing what exists: clean `gamelib:steam.verify.clean`; repaired without a count `gamelib:steam.verify.repaired`; finished `notify.finished.reparing` from the translation namespace; failed `gamelib:gamepage.installTab.failure.verify`; dismiss `gamelib:removalRefused.dismiss`. New keys under `gamepage.installTab.verifyResult` in `public/locales/en/gamelib.json`: `repairedCount_one` "Repaired {{count}} damaged file", `repairedCount_other` "Repaired {{count}} damaged files", `unconfirmed` "The store's check ended without saying how it went. Verify again to be sure, or see the log.", `busy` "Another task for this game or store is still running. Try Verify again when it has finished.", `steam` "Steam is checking the files. Its Downloads page shows the progress.", `offline` "You're offline. Verify needs an internet connection." For the `wineInstall` kind add a top-level group `wineManager.installFailed`: `title` "Couldn't install {{version}}", `download` "The download failed. Try again, and check your internet connection if it keeps failing.", `noLink` "This version has no usable download link. Refresh the list or choose another version.", `checksum` "The downloaded file is damaged. Try again.", `unpack` "The downloaded file couldn't be unpacked. It may be damaged, or the disk may be full.", `files` "GameLib couldn't read or write the files. Check the free disk space and the access to the install folder.", `other` "Details are in the log." Stripe and icon colour: success token for clean, repaired and finished; danger token for failed and wineInstall; the stack's default for unconfirmed, busy, offline and handed off. Use a compound selector with `.noticeStackToast` and add no position rules (the stylesheet gate checks this). Mount it in `AppNoticeStack` and extend the two NoticeStack tests.

`VersionRow.tsx`: `runVerify` awaits `repair`, calls `pushVerifyOutcome` with the overrides title or the title, and returns the result. A failed outcome and a rejection push only when the row is no longer mounted (a ref that an effect sets and its cleanup clears), because a mounted row shows them inline; the rejection is rethrown either way. Pass an `isFailure` that is true for the failed outcome only. Keep `useRowAction` with the same action name and no dialog, since source gates check both. Correct its doc comment about the runner's own failures. In `installTabRows.test.tsx` the repair mock answers an outcome instead of undefined.

i18n gates: run `LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib` for the new keys. The two new frontend sources are in the gate's scope: stage them, run `pnpm gen-i18n-gate-scope` for `meta/i18nForkTouchedFiles.json`, add them by hand and sorted to `meta/i18nGateScope.json`, and raise the two counts in `genI18nGateScope.test.ts` by 2 each (505 and 379 at HEAD; if a sibling merged first, add 2 to what is there) with a line in its history comment. Do not edit other languages' catalogues.
  </action>
  <verify>
Commit 1 (Rust report, shell, contract):
    <automated>set -o pipefail; (cd src-tauri && cargo test -p gamelib-app repair 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <fails_when>non-zero exit, or every "test result" line says "0 passed"</fails_when>
    <automated>set -o pipefail; (cd src-tauri && cargo test -p gamelib-app --test golden_repair 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <fails_when>non-zero exit, or the "test result" line says fewer than 4 passed</fails_when>
    <automated>set -o pipefail; (cd src-tauri && cargo test -p gamelib-shell --bin gamelib-shell game_control_native 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <fails_when>non-zero exit, or the "test result" line says "0 passed"</fails_when>
    <automated>set -o pipefail; (cd src-tauri && cargo clippy -p gamelib-app --all-targets -- -D warnings 2>&1 | tail -20 && cargo fmt -p gamelib-app -p gamelib-shell -- --check)</automated>
    <fails_when>non-zero exit (a clippy warning, or a diff printed by cargo fmt)</fails_when>
    <automated>set -o pipefail; npx jest --selectProjects Meta --runTestsByPath meta/__tests__/ipcDomainCensus.test.ts meta/__tests__/nativeChannelOwnership.test.ts meta/__tests__/genIpcContract.test.ts meta/__tests__/longRunningChannels.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -40</automated>
    <fails_when>non-zero exit, or fewer than 4 PASS lines (jest skips a path that does not exist)</fails_when>
    <automated>set -o pipefail; pnpm -s check:ipc-contract && pnpm -s codecheck 2>&1 | tail -20</automated>
    <fails_when>non-zero exit (a stale contract file, or a TypeScript error)</fails_when>
    <automated>test "$(grep -c RepairReport src-tauri/crates/gamelib-app/src/repair.rs)" -ge 1 # [HEAD=0 EXPECT>=1]</automated>
    <fails_when>non-zero exit</fails_when>
    <automated>npx prettier --check src/common/types.ts src/common/types/ipc/native.ts src/common/types/ipc/nativeChannels.json src/frontend/helpers/library.ts</automated>
    <fails_when>non-zero exit, or a file name after "[warn]"</fails_when>
Commit 2 (store, component, VersionRow, i18n):
    <automated>set -o pipefail; test -f src/frontend/state/__tests__/ActionOutcomeNotice.test.ts && test -f src/frontend/components/UI/ActionOutcomeNotice/__tests__/ActionOutcomeNotice.test.tsx && npx jest --selectProjects Frontend --runTestsByPath src/frontend/state/__tests__/ActionOutcomeNotice.test.ts src/frontend/components/UI/ActionOutcomeNotice/__tests__/ActionOutcomeNotice.test.tsx src/frontend/components/UI/NoticeStack/__tests__/NoticeStack.test.tsx src/frontend/components/UI/NoticeStack/__tests__/NoticeStackTwoToast.test.tsx src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabSource.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -40</automated>
    <fails_when>non-zero exit, or fewer than 7 PASS lines</fails_when>
    <automated>set -o pipefail; npx jest --selectProjects Meta --runTestsByPath meta/__tests__/genI18nGateScope.test.ts meta/__tests__/gamelibCatalogParity.test.ts meta/__tests__/i18nGlossary.test.ts meta/__tests__/lintTranslations.test.ts meta/__tests__/hardcodedStringGate.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -40</automated>
    <fails_when>non-zero exit, or fewer than 5 PASS lines</fails_when>
    <automated>set -o pipefail; pnpm -s lint-translations:gamelib 2>&1 | tail -5 && pnpm -s i18n-churn-guard && pnpm -s codecheck 2>&1 | tail -20</automated>
    <fails_when>non-zero exit, or a hard failure count above 0 in the lint-translations summary</fails_when>
    <automated>test "$(grep -c ActionOutcomeNotice src/frontend/components/UI/NoticeStack/index.tsx)" -ge 1 && test "$(grep -c pushVerifyOutcome src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx)" -ge 1 # [HEAD=0 EXPECT>=1] for each</automated>
    <fails_when>non-zero exit</fails_when>
    <automated>npx prettier --check src/frontend/state/ActionOutcomeNotice.ts src/frontend/state/__tests__/ActionOutcomeNotice.test.ts src/frontend/components/UI/ActionOutcomeNotice/index.tsx src/frontend/components/UI/ActionOutcomeNotice/index.scss src/frontend/components/UI/ActionOutcomeNotice/__tests__/ActionOutcomeNotice.test.tsx src/frontend/components/UI/NoticeStack/index.tsx src/frontend/components/UI/NoticeStack/__tests__/NoticeStack.test.tsx src/frontend/components/UI/NoticeStack/__tests__/noticeStackStylesheetGate.test.ts src/frontend/screens/Game/GamePage/components/InstallTab/VersionRow.tsx src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx meta/i18nCatalogPresenceBaseline.json meta/i18nForkTouchedFiles.json meta/i18nGateScope.json meta/__tests__/genI18nGateScope.test.ts</automated>
    <fails_when>non-zero exit, or a file name after "[warn]"</fails_when>
  </verify>
  <done>A Verify press on any store ends in exactly one message in the app that is true for how it ended (none when the user stopped it): inline for a failure while the row is on screen, a notice otherwise. No run without evidence reads as finished. Two commits exist, each with its commands above passed. `public/locales/en/gamelib.json`, `ipcSchemaSnapshot.json` and the golden `deltas.json` are prettier-ignored, so they are left out of the formatter check: match the surrounding indentation by hand.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: A failed Wine or Proton install is announced, and its row stays plainly not installed</name>
  <files>src-tauri/crates/gamelib-wine/src/manager/install.rs, src-tauri/src/wine_dispatch.rs, src-tauri/src/ipc_contract.rs, src/common/types.ts, src/common/types/ipc/native.ts, src/common/types/ipc/nativeChannels.json, src/common/types/ipc/ipcSchemaSnapshot.json, src/frontend/screens/WineManager/components/WineItem/index.tsx, src/frontend/screens/WineManager/components/WineItem/__tests__/wineItemInstallFailed.test.tsx</files>
  <read_first>src-tauri/crates/gamelib-wine/src/manager/install.rs:1-140 (Outcome, Fail) and 285-440, 480-630, its tests near :835; src-tauri/crates/gamelib-engine/src/fetch.rs:188-205 (FetchError); src-tauri/src/wine_dispatch.rs:445-489 and tests at :2240 and :2284; src/frontend/screens/WineManager/components/WineItem/index.tsx; src/frontend/screens/WineManager/state.ts; the WineItem check in src/frontend/screens/Game/GamePage/actions/__tests__/longRunningCallSiteGuard.test.ts</read_first>
  <behavior>
    - A download that is not an archive ends as error at step `unpack`; the store entry stays not installed, and the log line still names the category
    - A fetch that fails with `FetchError::Io` (the file could not be written, as on a full disk): `files`, never `download`
    - Network, status and header failures of the file or of the checksum list: `download`. No download link: `noLink`. A checksum that does not match: `checksum`. Archive not readable, folders, backup: `files`. The release list or its store: `other`
    - Each step's text gives advice only for its own cause; only `download` names the internet connection
    - The channel answers `success`, `abort`, or `error` with its step; a refused argument is still a rejection
    - WineItem: `error` pushes one notice with the version and step and the row reads "Installation Failed" with the Install button; `abort` and `success` push nothing; a rejection pushes one without a step and is logged; pressing Install again clears the row's text
  </behavior>
  <action>
Failing tests first.

`install.rs`: add a `FailedStep` enum (Copy, with an `as_str` giving `download`, `noLink`, `checksum`, `unpack`, `files`, `other`) and let `Outcome::Error` carry it. In the match on the download (:375-385) give `FetchError::Io` its own category word, `write-archive`; today it shares `download` with the network failures. Map the words: `checksum-fetch`, `download` to download; `no-download-link` to noLink; `checksum` to checksum; `extract` to unpack; `write-archive`, `read-archive`, `install-dir`, `install-dir-not-a-directory`, `backup`, `make-folder` to files, and the folder creation at :497 too; the store and release-list errors (:537-566) and any unknown word to other. Map in one function with a unit test over all the words, and test the write failure through `install` with a fetch double in the test module that answers `Io`. `Outcome::as_str()` keeps answering `error`, so its other callers (`gamelib-wine/src/lib.rs`, `gamelib-launch/src/prepare/deps.rs`) stay as they are. The other log lines, the OS notifications and the progress pushes stay as they are; the notice does not replace them. Update the assertion near :835.

`wine_dispatch.rs`: `install_channel` answers an object with the outcome and, for an error, the step. Correct its doc comment and the two tests that expect null, and add an end-to-end test through the arm with a served file that is not an archive.

Contract: `WineInstallResult` in `src/common/types.ts`, `installWineVersion` in `native.ts:438` and the `returns` text in `nativeChannels.json`, then `pnpm gen:ipc-contract`.

`WineItem/index.tsx`: inside the existing `install` function, keep the direct call on `window.api` and its catch (a source gate reads them), read the answer, and on an error outcome call `pushWineInstallFailure` with the version and step and set a local failed flag; the catch logs as today, then does the same without a step. Clear the flag when an install starts. When the flag is set, the version is not installed and nothing is running, the size cell shows the existing translation key `notify.install.error` "Installation Failed" instead of the size. An update of an installed version that fails keeps its size and still gets the notice. Correct the comment that says the outcome arrives by push.
  </action>
  <verify>
    <automated>set -o pipefail; (cd src-tauri && cargo test -p gamelib-wine --features testing manager::install 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <fails_when>non-zero exit, or every "test result" line says "0 passed"</fails_when>
    <automated>set -o pipefail; (cd src-tauri && cargo test -p gamelib-wine --test golden_wine_manager 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <fails_when>non-zero exit, or the "test result" line says "0 passed"</fails_when>
    <automated>set -o pipefail; (cd src-tauri && cargo check -p gamelib-launch 2>&1 | tail -20 && cargo test -p gamelib-shell --bin gamelib-shell wine_dispatch 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <fails_when>non-zero exit, or the "test result" line says "0 passed"</fails_when>
    <automated>set -o pipefail; (cd src-tauri && cargo clippy -p gamelib-wine --all-targets -- -D warnings 2>&1 | tail -20 && cargo fmt -p gamelib-wine -p gamelib-shell -- --check)</automated>
    <fails_when>non-zero exit (a clippy warning, or a diff printed by cargo fmt)</fails_when>
    <automated>set -o pipefail; test -f src/frontend/screens/WineManager/components/WineItem/__tests__/wineItemInstallFailed.test.tsx && npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/WineManager/components/WineItem/__tests__/wineItemInstallFailed.test.tsx src/frontend/screens/Game/GamePage/actions/__tests__/longRunningCallSiteGuard.test.ts src/frontend/components/UI/ActionOutcomeNotice/__tests__/ActionOutcomeNotice.test.tsx 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -40</automated>
    <fails_when>non-zero exit, or fewer than 3 PASS lines</fails_when>
    <automated>set -o pipefail; npx jest --selectProjects Meta --runTestsByPath meta/__tests__/longRunningChannels.test.ts meta/__tests__/genIpcContract.test.ts meta/__tests__/nativeChannelOwnership.test.ts meta/__tests__/hardcodedStringGate.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -40</automated>
    <fails_when>non-zero exit, or fewer than 4 PASS lines</fails_when>
    <automated>set -o pipefail; pnpm -s check:ipc-contract && pnpm -s codecheck 2>&1 | tail -20</automated>
    <fails_when>non-zero exit (a stale contract file, or a TypeScript error)</fails_when>
    <automated>test "$(grep -c FailedStep src-tauri/crates/gamelib-wine/src/manager/install.rs)" -ge 1 && test "$(grep -c write-archive src-tauri/crates/gamelib-wine/src/manager/install.rs)" -ge 1 && test "$(grep -c pushWineInstallFailure src/frontend/screens/WineManager/components/WineItem/index.tsx)" -ge 1 # [HEAD=0 EXPECT>=1] for each</automated>
    <fails_when>non-zero exit</fails_when>
    <automated>npx prettier --check src/common/types.ts src/common/types/ipc/native.ts src/common/types/ipc/nativeChannels.json src/frontend/screens/WineManager/components/WineItem/index.tsx src/frontend/screens/WineManager/components/WineItem/__tests__/wineItemInstallFailed.test.tsx</automated>
    <fails_when>non-zero exit, or a file name after "[warn]"</fails_when>
  </verify>
  <done>A version that cannot be downloaded, checked, unpacked or stored shows a notice naming it and the reason, and its row reads Installation Failed with the Install button. A cancelled install shows nothing. The test sets `window.api` before it imports WineItem, because `state.ts` subscribes at import. `ipcSchemaSnapshot.json` is prettier-ignored and left out of the formatter check.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: The game page survives a failed read of the install details</name>
  <files>src/frontend/types.ts, src/frontend/screens/Game/GameContext.tsx, src/frontend/screens/Game/GamePage/index.tsx, src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx, src/frontend/screens/Game/GamePage/components/DownloadSizeInfo.tsx, src/frontend/screens/Game/GamePage/components/InstallTab/SizeRow.tsx, src/frontend/screens/Game/ModifyInstallModal/index.tsx, src/frontend/screens/Game/ModifyInstallModal/GOG/index.tsx, src/frontend/screens/Game/ModifyInstallModal/__tests__/modifyInstallInfoFailed.test.tsx, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json</files>
  <read_first>src/frontend/screens/Game/GamePage/index.tsx:160-175, 312-385, 470-560; src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx; src/frontend/screens/Game/ModifyInstallModal/GOG/index.tsx:35-60 and 128-175; the SizeRow checks in installTabSource.test.ts:66-80</read_first>
  <behavior>
    - A playing GOG game whose install info answers null: the page and its Install tab stay, no `.errorComponent`, one error line however often it renders
    - The same when the invoke rejects
    - A not-installed game: both sizes read Unknown and the failure shows with Retry; Retry asks once more, and an answer replaces the failure with the sizes
    - Another platform or game asks again and starts without the old failure
    - The three existing tests stay green: one ask per page open
    - Modify dialog: with the read failed it shows the failure and Retry instead of the endless spinner; the GOG form does the same for its own read, but once loaded, a failed read after a branch change keeps the form
    - A failed read of the game settings still shows the error page, logged once
  </behavior>
  <action>
Failing tests first. Make the install-info answer of the existing test's `window.api` proxy scriptable (value, null, rejection), and correct its comment, which describes the behaviour being removed.

`GamePage/index.tsx`: a null or rejected answer sets a new `installInfoFailed` state and writes one line to the console and one to the log naming the title and store; it no longer touches `hasError`. Remove the throw and its message. Each new ask clears the flag, and a superseded ask still changes nothing. Add an attempt counter as a dependency of the effect and a `retryInstallInfo` callback that raises it. Remove the log call from the render branch: both places that set `hasError` or the new flag log on their own. The error page stays for the settings read only. Put both names in the context value.

`types.ts` and `GameContext.tsx`: `installInfoFailed` and `retryInstallInfo` as optional members, because four typed test fixtures build whole context objects.

`DownloadSizeInfo.tsx`: with the flag set, both rows read the existing `game.installSizeUnknown` "Unknown", and the first row gets `FactRow`'s `failure` with the new text `gamelib:gamepage.installTab.failure.installInfo` "Couldn't load the install details. Details are in the log." and the existing `gamelib:gamepage.installTab.retry`. The Steam branch is unchanged. `VersionRow` needs no change: without install info it already falls back.

`SizeRow.tsx` passes the flag and the callback to `ModifyInstallModal`; keep the existing props as they are written (source gate). In `ModifyInstallModal/index.tsx` show `RowFailure` with the same two texts instead of the spinner when the read failed. For GOG, hand the form a callback for the failure of its own read; the parent then shows `RowFailure`, and Retry clears that state so the form mounts and asks again. In `GOG/index.tsx` replace the open handling with a call of that callback on a null or rejected answer, only while the form has never loaded, ignoring answers of superseded asks; add no text there, since that file is declared as unscanned i18n debt. Add no further store check in `ModifyInstallModal/index.tsx`: the narrowing baseline counts them. The dialog may render outside the Install tab's element, where that tab's danger colour is not defined; the message then takes the dialog's text colour, which is fine.

Run `LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib` for the one new key. No change in the GOG crate: its goldens pin the log lines, and why gogdl printed nothing is not known yet.
  </action>
  <verify>
    <automated>set -o pipefail; test -f src/frontend/screens/Game/ModifyInstallModal/__tests__/modifyInstallInfoFailed.test.tsx && npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx src/frontend/screens/Game/ModifyInstallModal/__tests__/modifyInstallInfoFailed.test.tsx src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabSource.test.ts src/frontend/screens/Game/GamePage/components/InstallTab/__tests__/installTabRows.test.tsx src/frontend/screens/Game/GamePage/__tests__/gamePageActionDock.test.ts src/frontend/screens/Game/GamePage/__tests__/wikiLinkTrans.realI18next.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -40</automated>
    <fails_when>non-zero exit, or fewer than 6 PASS lines</fails_when>
    <automated>set -o pipefail; npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/Game/GamePage/__tests__/gamePageGate.test.tsx src/frontend/screens/Game/GamePage/__tests__/gamePageLibraryRefetch.test.tsx src/frontend/screens/Game/GamePage/__tests__/gamePageBackButton.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -40</automated>
    <fails_when>non-zero exit, fewer than 3 PASS lines, or fewer than the 24 tests that pass before the change</fails_when>
    <automated>set -o pipefail; npx jest --selectProjects Meta --runTestsByPath meta/__tests__/gameInfoNarrowingCeiling.test.ts meta/__tests__/hardcodedStringGate.test.ts meta/__tests__/genI18nGateScope.test.ts meta/__tests__/gamelibCatalogParity.test.ts meta/__tests__/lintTranslations.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -40</automated>
    <fails_when>non-zero exit, or fewer than 5 PASS lines</fails_when>
    <automated>test "$(grep -cF 'Cannot get game info' src/frontend/screens/Game/GamePage/index.tsx)" -eq 0 # [HEAD=1 EXPECT==0]</automated>
    <fails_when>non-zero exit</fails_when>
    <automated>test "$(grep -cF 'installInfoFailed' src/frontend/screens/Game/GamePage/index.tsx)" -ge 1 && test "$(grep -cF 'installInfoFailed' src/frontend/screens/Game/GamePage/components/DownloadSizeInfo.tsx)" -ge 1 && test "$(grep -cF 'RowFailure' src/frontend/screens/Game/ModifyInstallModal/index.tsx)" -ge 1 # [HEAD=0 EXPECT>=1] for each</automated>
    <fails_when>non-zero exit</fails_when>
    <automated>set -o pipefail; pnpm -s lint-translations:gamelib 2>&1 | tail -5 && pnpm -s i18n-churn-guard && pnpm -s codecheck 2>&1 | tail -20 && pnpm -s lint:src 2>&1 | tail -20</automated>
    <fails_when>non-zero exit, or a hard failure count above 0 in the lint-translations summary</fails_when>
    <automated>npx prettier --check src/frontend/types.ts src/frontend/screens/Game/GameContext.tsx src/frontend/screens/Game/GamePage/index.tsx src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx src/frontend/screens/Game/GamePage/components/DownloadSizeInfo.tsx src/frontend/screens/Game/GamePage/components/InstallTab/SizeRow.tsx src/frontend/screens/Game/ModifyInstallModal/index.tsx src/frontend/screens/Game/ModifyInstallModal/GOG/index.tsx src/frontend/screens/Game/ModifyInstallModal/__tests__/modifyInstallInfoFailed.test.tsx meta/i18nCatalogPresenceBaseline.json</automated>
    <fails_when>non-zero exit, or a file name after "[warn]"</fails_when>
  </verify>
  <done>A failed read of the install details leaves the game page and its running-game controls in place, writes one line from the page, and shows a retryable message only where the details are needed: the sizes of a game that is not installed, and the Modify dialog. `public/locales/en/gamelib.json` is prettier-ignored and left out of the formatter check.</done>
</task>

</tasks>

<threat_model>
ASVS level 1; block on high. No package is installed and no channel is added; two channels answer an object instead of null.

## Trust Boundaries

| Boundary | Description |
| -------- | ----------- |
| store helper output to GameLib | text of legendary, gogdl and nile is read to decide an outcome |
| release feed and store titles to the UI | version names and game titles are shown in a notice |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
| --------- | -------- | --------- | -------- | ----------- | --------------- |
| T-hqh-01 | Information disclosure | `repair.rs` report and log text | medium | mitigate | Only fixed words and a parsed count cross to the renderer; refusal log texts are fixed and quote no helper output (paths, tokens in URLs) |
| T-hqh-02 | Spoofing | outcome readers in `repair.rs` | low | mitigate | Lines match from their start at the helper's own marker; anything not understood is `unconfirmed`, never success; tested with a title that holds the words of a table row |
| T-hqh-03 | Tampering | version or title in the notice | low | mitigate | React text only, no HTML and no link built from it |
| T-hqh-04 | Denial of service | notice queue | low | mitigate | Capped at 5, oldest dropped; Retry of the install details is one ask per click |
| T-hqh-05 | Repudiation | failed installs and checks | low | accept | The existing log lines stay unchanged beside the notice |
</threat_model>

<verification>
Each task carries its own checks; run them per file and per crate, with output filtered as written. Keep `set -o pipefail` in the same
shell call as the piped command, since each call starts a new shell: without it the filter's exit code hides a failed test. Needs bash or
zsh. Notes for a worktree:

- Use a private `CARGO_TARGET_DIR` outside the repo, not shared with another worktree. The shell crate also needs `build/renderer`
  (`pnpm exec vite build`); `build/` is gitignored.
- Tasks 1 and 2 both change the contract files and `src/common/types.ts`, and Tasks 1 and 3 both change the English catalogue and its
  presence baseline, so the tasks run in order.
- Siblings of this batch change some of the same files: 261227-hqe the contract (`native.ts`, `nativeChannels.json`,
  `ipcSchemaSnapshot.json`, `ipc_contract.rs`), and 261227-hqe and 261227-hqg the English catalogue and its presence baseline. Merge the
  hand-written ones by hand, then regenerate the snapshot, the Rust contract and the baseline instead of resolving them.
- Not touched: the todo files, STATE.md, ROADMAP.md, `src-tauri/src/app_update_native.rs`,
  `src-tauri/crates/gamelib-app/src/app_update.rs`, `.github/workflows/release-tauri.yml`.
- After the last task, `graphify update .` keeps the code graph current.

## Owed live checks (operator)

Not run by the executor. Windows:

1. Play a GOG game (Balrum, as in the report) and open its page while it runs. The page stays, also if `gamelib.log` shows that the install
   details could not be read. Pulling the network after Play and reopening the page is not the same case: offline asks nothing.
2. Epic: Verify an intact game, then one with a damaged file. The notice says "All files verified", then the number of repaired files, also
   when you left the page before it ended.
3. GOG: Verify with a damaged file. Amazon: Verify says "Finished Repairing". With less free space than the size of the Amazon game it must
   say that Verify failed.
4. Epic: Verify one game while another Epic game downloads. The notice says that another task is still running, not that it finished.

macOS:

5. Epic Verify, and Verify of a Steam game over the bridge and of a native Steam game (the latter may say that Steam is checking the files).
6. The notice is visible with a store page open in the app, with the frameless window on and off.
7. Verify while offline says so.

Linux:

8. Install a Proton version whose download is cut off or cannot be unpacked. A notice names the version and the reason, and the row reads
   "Installation Failed" with the Install button. With a full disk the text names the disk, not the connection.
9. Steam Deck game mode, if at hand: the Verify notice shows there, where no system notification does.
</verification>

<success_criteria>
- Every truth in `must_haves` holds, each with a regression test that fails on the main it forks from.
- No second notice mechanism and no new dialog; existing texts are reused where they fit.
- The owed live checks and follow-ups are carried into the SUMMARY.

## Follow-ups to record in the SUMMARY (not planned here)

- **The game-page todo stays open.** The SUMMARY must say so: Task 3 fixes the page, but why gogdl printed nothing right after Play is not
  known. It needs `gamelib.log` from the Windows machine around the launch. A non-zero exit already logs "Error running command", so an
  excerpt without that line points at gogdl exiting 0 with no output.
- **A full disk during an install or update ends as a success** ("Also seen" in the Verify todo). The helpers' source confirms it, and
  GameLib does not read the lines: legendary logs `Writing for ... failed!`, registers the game as installed and exits 0; gogdl logs
  `Task writer failed` and exits 0; nile logs `Not enough space available` and exits 0. Verify is covered by Task 1, installs are not. This
  needs its own todo.
- `2026-12-07-game-page-install-info-failure-shows-generic-error.md` reports the same page message. It is not in this checkout (the game-page
  todo names it as untracked on the Windows machine); check there whether Task 3 closes it.
- **An Epic Verify checks the game itself, not its installed DLC.** That is how `legendary repair` works and was so before this plan; the
  SUMMARY must say it. A DLC is its own legendary app, so checking it needs a repair run of its own.
- A Steam Verify refused because the game is busy reads as "Verify failed", with the reason in the log. Its own text needs a marker carried
  from the bridge's op through the orchestrator to the repair channel, since the refusal arrives as a translated sentence.
- An Epic repair with more than 512 KB of helper output ends as "without saying how it went". nile neither counts repairs nor reports a file
  it could not download, so an Amazon "Finished Repairing" proves the check, not the repair.
</success_criteria>

<output>
Create `261227-hqh-SUMMARY.md` next to this plan when done
</output>
