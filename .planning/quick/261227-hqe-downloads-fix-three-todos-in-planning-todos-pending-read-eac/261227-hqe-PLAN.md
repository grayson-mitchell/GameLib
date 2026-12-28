---
phase: quick-261227-hqe
plan: 01
type: execute
wave: 1
depends_on: []
autonomous: true
files_modified:
  - src-tauri/crates/gamelib-downloads/src/actor.rs
  - src-tauri/crates/gamelib-downloads/src/element.rs
  - src-tauri/crates/gamelib-downloads/src/handle.rs
  - src-tauri/crates/gamelib-downloads/src/notify.rs
  - src-tauri/crates/gamelib-downloads/src/run.rs
  - src-tauri/crates/gamelib-downloads/tests/regressions.rs
  - src-tauri/crates/gamelib-downloads/tests/common/fakes.rs
  - src-tauri/crates/gamelib-gog/src/redist.rs
  - src-tauri/crates/gamelib-gog/src/runner.rs
  - src-tauri/crates/gamelib-gog/tests/golden_install.rs
  - src-tauri/src/downloads_dispatch.rs
  - src-tauri/src/downloads_host.rs
  - src-tauri/src/ipc_contract.rs
  - src/common/types.ts
  - src/common/types/ipc/native.ts
  - src/common/types/ipc/nativeChannels.json
  - src/common/types/ipc/ipcSchemaSnapshot.json
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts
  - src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/status.test.ts
  - public/locales/en/gamelib.json
  - meta/i18nCatalogPresenceBaseline.json
files_deleted: []
must_haves:
  truths:
    - "Pausing the running download starts the next waiting one; the paused one stays in the queue, marked paused"
    - "Removing or cancelling a download that is running or paused at the top starts the next waiting one"
    - "Any paused download can be resumed by its own button; it waits its turn and never interrupts the one that is running"
    - "A Steam download left over from an earlier session starts only when the user resumes that download, whatever else is paused, removed, resumed or queued"
    - "Pausing the GOG redistributables also holds the games that need them, while other downloads go ahead; the queue never holds two redistributables entries"
    - "A lost connection holds the whole queue, and a download queued offline behind others waits, even when all of them are paused; coming back online starts them without resuming what the user paused"
    - "A gogdl run that gives up on a write (or, on Linux, on the game data) and exits 0 is a failed download: it is not listed as done and records no install"
    - "The GOG redistributables are queued ahead of a game only when one it needs is not installed"
    - "A download or update notification names the game for Steam too, and never shows an app id as its title"
  artifacts:
    - path: "src-tauri/crates/gamelib-downloads/src/actor.rs"
      provides: "Per-download user pause and deferral; the queue moves on after a pause, a cancel or a removal"
      contains: "ResumeEntry"
    - path: "src-tauri/crates/gamelib-gog/src/runner.rs"
      provides: "gogdl's reported failures turned into an error whatever the exit code"
      contains: "Task writer failed"
    - path: "src-tauri/crates/gamelib-gog/src/redist.rs"
      provides: "Whether the installed redistributables cover a game's dependencies"
      contains: "pub fn covers"
    - path: "src-tauri/src/downloads_host.rs"
      provides: "Steam arm of the library lookup behind notification titles"
      contains: "gamelib_steamlib::dispatch::facade::current"
    - path: "public/locales/en/gamelib.json"
      provides: "The text shown when no title is known"
      contains: "unknownGame"
  key_links:
    - from: "src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx"
      to: "src-tauri/src/downloads_dispatch.rs"
      via: "window.api.resumeCurrentDownload(appName, runner), decoded by parse_resume"
    - from: "src-tauri/src/downloads_dispatch.rs"
      to: "src-tauri/crates/gamelib-downloads/src/actor.rs"
      via: "Command::ResumeEntry"
    - from: "src-tauri/crates/gamelib-downloads/src/actor.rs"
      to: "src-tauri/crates/gamelib-downloads/src/actor.rs"
      via: "settled calls advance for a paused run, instead of end_loop"
    - from: "src-tauri/src/downloads_host.rs"
      to: "src-tauri/crates/gamelib-gog/src/redist.rs"
      via: "gog_redist_element asks redist::covers over the parsed redist manifest"
    - from: "src-tauri/crates/gamelib-downloads/src/run.rs"
      to: "src-tauri/crates/gamelib-downloads/src/notify.rs"
      via: "one shared title function for start toasts, end toasts and the failure dialog"
---

<objective>
Fix three download todos: a pause or a removal must start the next waiting download, a GOG download that installed nothing must not be listed as finished, and a notification must name the game.

Purpose: today one paused download blocks everything behind it, a failed GOG download can look like a success, and Steam update notifications show a number for a title.
Output: the changed queue rules with a Resume button per paused download, a corrected GOG result with no needless redistributables run, correct titles, and regression tests for all three.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
The three todos, in `.planning/todos/pending/` (read them, do not edit them):

- `2026-12-25-pausing-or-removing-a-download-does-not-start-the-next.md`. Its **operator decision (2026-12-27)** is binding: "Pausing or removing the running download starts the next waiting one. A resumed download waits its turn; it does not pre-empt."
- `2026-12-25-resumed-gog-download-listed-finished-with-nothing-installed.md`
- `2026-12-22-notification-title-shows-an-app-id-instead-of-the-game.md`

Line numbers below are at `ac268dd1d9`; none of the files cited had changed by `2105f7f5ce`. None of the three todos is already fixed.

## Causes found

**1. The queue stops at a paused download.** All in `src-tauri/crates/gamelib-downloads/src/actor.rs`:

- `:819-825`: when a run ends while the queue is paused, `settled` calls `end_loop` and nothing starts. "Paused" is one state for the whole queue, so there is no such thing as one paused item.
- `:1029-1056`: `cancel` takes the entry out but never calls `advance`. It relies on the run's own end to move on, and the run of a paused download has already ended.
- `:229-231`: `Command::Remove` only calls `remove_from_queue`, which starts nothing either.
- `:953-972`: `resume` names no download. It lifts the pause of every entry and starts the head, so a paused entry further down cannot be resumed by itself. The "Up Next" rows have no Resume button (`DownloadManagerItem/index.tsx`: the second button needs `current`).

**2. A GOG download that failed counts as finished.** Proven from the pinned gogdl 1.3.0 (`meta/releaseTags.ts:43`), read in its public source:

- When a file write fails, `task_executor.py:793` logs `[TASK_EXEC] CRITICAL: Task writer failed`. `run()` then answers "cancelled", and `v1.py`, `v2.py`, `linux.py` and `dependencies.py` simply return. **gogdl exits 0** and writes no manifest. On Linux, `[LINUX] ERROR: Could not fetch game data.` also ends in exit 0, with an empty file list.
- `src-tauri/crates/gamelib-gog/src/game/install.rs:144-149`, `game/update.rs:329-337` and `redist.rs:327` look only at `abort` and `error`, so exit 0 is a success: the game is recorded as installed and the download answers done.
- The redistributables: `src-tauri/src/downloads_host.rs:714` skips them only when the game lists **no** dependency and the folder exists. A game that lists any dependency gets them again at every install, however recently they ran.

**What is not proven.** Whether the run of 11:35:53 ended this way. That needs the Windows machine's per-game `install.log` of that run, and `gamelib.log` from 11:35:53 to 11:35:56. The line quoted in the todo, "added to download manager finished", does not settle it: `add_to_finished` writes it for done, failed and cancelled alike. This plan fixes what the code proves and guesses nothing further.

**3. Steam titles are never looked up.** `src-tauri/src/downloads_host.rs:126-147`: `InstalledStores::game_info` has arms for gog, legendary, nile and sideload, and `_ => None` for Steam. `game_title` (`:768`) therefore answers nothing for every Steam game. `src-tauri/crates/gamelib-downloads/src/run.rs:60-65` then falls straight back to the app name for the "started" toasts, without trying the title queued with the download. `notify.rs:29-35` and `actor.rs:1064-1070` do try it, which is why only the "update started" toast showed a number. All three end in the raw app id.
</context>

<queue_rules>
The rules Task 1 implements. They were checked by reading against the existing tests and goldens; no test was run.

- **The first entry of the queue is the current one**, always. The hero card, the badge and `downloads_launch_gate.rs` read `elements[0]`. When the queue moves past a paused entry, the entry that starts moves to the front and the others keep their order. `[a, b, c]` with `a` paused becomes `[b, a, c]`.
- **What starts next:** the first entry that may start. An entry may not start while one of these is true:
  1. The user paused it (`userPaused` on its entry, persisted as today).
  2. It is **deferred**: a Steam download this process booted with, which the user has not asked for yet (D-03).
  3. It is a Windows GOG game that needs the redistributables, and a paused `gog-redist` entry is ahead of it.
- **The connection holds the whole queue.** While offline, a start is held, whichever way it came about. That hold is never persisted. One exception stays as today: a new download that is queued offline and is alone in the queue fails at once, so the user is told while still looking at it. The goldens `run/install_offline` and `run/update_offline` record that, and `run_family_full_order` replays them through the actor.
- **Deferred Steam downloads.** Being deferred is a property of the entry, held in memory. It ends only when the user resumes that entry, or asks for the same title again from its page (as today). The pass that `Command::Startup` makes stops at the first one, surfaces it as today and leaves the queue idle, even with other downloads behind it: `startup_steam_head` asserts that. Every other pass skips it. When a pass starts something behind it, the skipped entry is marked `userPaused`, so it shows as paused, has its own Resume button, and still waits after a restart. When nothing else may start, the first deferred entry is surfaced instead, and nothing starts.
- **Redistributables.** At most one `gog-redist` entry is queued. Another game's needs are added to it. If the user cancels or removes it, the games behind it start without it, as they do today after a failed redistributables run; the boot check (`gamelib-gog/src/boot/init.rs`, `redist_check`) queues it again at the next start when an installed game needs it. So no game is held for ever: the entry can always be resumed or removed.
- **State when nothing may start:** `idle` for an empty queue or a surfaced deferred download, otherwise `paused`.
- **Resume by name** clears that download's pause or deferral. If nothing is running it starts now; otherwise it waits in its place and nothing is interrupted.
- **No golden may change**, in the queue family or in the run family, which is replayed through the actor too. Every recorded scenario with a pause holds a single download, and the two with a deferred Steam download only use Startup and Resume, where old and new rules agree. A golden that turns red means the change is wrong; do not edit fixtures.
</queue_rules>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Pausing or removing a download starts the next one, and a paused one can be resumed by itself</name>
  <files>src-tauri/crates/gamelib-downloads/src/actor.rs, src-tauri/crates/gamelib-downloads/src/element.rs, src-tauri/crates/gamelib-downloads/src/handle.rs, src-tauri/crates/gamelib-downloads/tests/regressions.rs, src-tauri/crates/gamelib-downloads/tests/common/fakes.rs, src-tauri/src/downloads_dispatch.rs, src-tauri/src/ipc_contract.rs, src/common/types/ipc/native.ts, src/common/types/ipc/nativeChannels.json, src/common/types/ipc/ipcSchemaSnapshot.json, src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx, src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts, src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/status.test.ts</files>
  <read_first>
    - `src-tauri/crates/gamelib-downloads/src/actor.rs`, lines 1-60 and 74-1100
    - `src-tauri/crates/gamelib-downloads/tests/regressions.rs`, lines 1-120 (the rig) and the tests named below
    - `src-tauri/src/downloads_dispatch.rs`, lines 365-455 and 1012-1063
    - `src/common/types/ipc/nativeChannels.json`, the entries `clearCache` (optional arguments), `resumeCurrentDownload` and `cancelDownload`
    - `src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx` and `status.ts`
  </read_first>
  <behavior>
    New tests in `regressions.rs`, written first and seen to fail:
    - Pause with `[a, b]`: nothing starts until a's abort settles; then b runs, the persisted order is `[b, a]`, a carries `userPaused`, a's toast is "Installation Paused", and the history is empty.
    - Cancel a paused `a` with b waiting: b starts at once. The same with `Remove`.
    - `[a, b, c]`, pause a, b runs, `ResumeEntry` a: b is not interrupted; after b, a runs; then c.
    - Restart with `[570, 571]`, both Steam: after `Startup`, neither a cancel, nor a `Remove`, nor a pause of 570 starts 571 (three cases). The state is idle and 571 is the first entry. `Resume` then starts 571 and only it.
    - The same two, `Resume` of 570, and 570 finishes: 571 does not start.
    - Restart with `[570, b paused]`: `ResumeEntry` b starts b and not 570. 570 is now marked paused behind it, and `ResumeEntry` 570 lets it run after b.
    - Restart with `[570]`, `Startup`, then a new download c is queued: c starts, 570 does not.
    - Queueing 570 again by hand starts it, as today, also when the queue had marked it `userPaused` because it was passed over: asking for a deferred title by hand ends the deferral and clears that mark. The same with `unattended: true` does neither. An entry that is not deferred and that the user paused keeps its pause when queued again.
    - With a paused `gog-redist`: a Windows GOG game whose redistributables lookup failed carries no `needsNoRedist` and is held; a held game that is queued again without a lookup stays held; one that carries the mark keeps it when queued again; and a mark sent by the caller is removed.
    - `ResumeEntry` when nothing runs starts that download at once. With two paused downloads, only the named one loses its pause.
    - Everything paused: the state is `paused`; a newly queued download starts.
    - Pause a, go offline before a's abort settles: b does not start until the connection is back, and a stays paused.
    - Offline with only a paused `a` in the queue, once after going offline and once after a restart that was offline from the start: a newly queued c is not run, the history stays empty and the state is `paused`; online starts c and not a. Resuming a paused download while offline holds it instead of failing it.
    - A Windows GOG game queued offline into an empty queue with its redistributables ahead of it: both wait, and online runs them in order. A single new download queued offline into an empty queue still fails at once (the two run goldens prove it).
    - A user pause during an offline hold: coming online starts b, not a.
    - Restart with `[a paused, b]` and with `[b, a paused]`: after `Startup`, b runs and a stays paused.
    - `[gog-redist, w, c]`, where w is a Windows GOG game that needs it and c is an Epic one: pausing `gog-redist` starts c and not w. After its Resume and c's end, `gog-redist` runs, then w. Without c nothing starts and the state is `paused`. A restart with the entry paused keeps w held.
    - While `gog-redist` is paused, queueing a second Windows GOG game that needs other dependencies leaves one `gog-redist` entry, which lists both games' dependencies, and holds the second game too. A Windows GOG game that needs none goes ahead.
    - The second game queued while `gog-redist` runs: still one entry; it runs again with the added dependencies before either game starts.
    - Cancelling and removing the paused `gog-redist` each start w.
    - Cancel with Delete Files on a paused download that is not the current one deletes its files; on one that never started it deletes nothing.
    - `Remove` naming the running download stops it, keeps its files and moves on.
    - Queueing a paused, partly downloaded title again keeps its pause and its `startTime`.
    Shell (`downloads_dispatch.rs` tests): no argument gives `Command::Resume`; app plus runner gives `Command::ResumeEntry`; one argument, an empty or 257-character app, an unknown runner, a null and a third argument are refused.
    Frontend (`status.test.ts`): a waiting row with `userPaused` offers Resume and the paused label; a waiting row that has started asks before removing; one that has not started is removed directly; a current row and a finished row are unchanged.
  </behavior>
  <action>
    Implement the rules in the `queue_rules` section, per the operator decision of 2026-12-27.

    Two commits, in this order: the queue actor with its tests, then the IPC and the UI. The verify block says which commands belong to which.

    **Commit 1: the queue actor.**

    Actor state. Replace `pause_holds`, `auto_paused` and `held_at_startup` with one flag, `held_offline`: the whole queue waits for the connection. Add the set of deferred entries, filled in `spawn_actor` with the booted entries that `is_steam_managed_externally` names. An entry leaves the set when the user resumes it, when it is queued again without `unattended`, and when it leaves the queue. In `InFlight`, replace `aborted: bool` with why the run was stopped: not stopped, paused, or cancelled. A cancel overrides a pause; a pause never overrides a cancel. A quit counts as a pause.

    Replace the `startup` flag with a small enum for what a pass of `advance` was made for, with three values. *Startup* is the pass that `Command::Startup` itself makes; it stops at a deferred entry. *Alone* is the pass `add` makes for a new entry that is then the only one in the queue; it is the offline exception. *Next* is every other pass: a run's end, a pause, a cancel, a removal, any other enqueue, a resume and the online edge. It is an argument of `advance` and `start_or_defer` and a field of `Report::HeadChecked`, so that it survives the wait for that check. `InFlight` and `QueuedStart` lose their `startup` field; what they start or continue is a *Next* pass.

    `advance`, in this order. Quit and exit checks as today. Empty queue: clear the hold, and if the state was Paused go to Idle and emit; otherwise `end_loop`. `held_offline`: state Paused, publish, return. Find the first entry that is neither user-paused nor held behind a paused `gog-redist`; if there is none, `current` is the first entry, the state is Paused, and emit only when the state changed. Drop that entry when it is malformed, as today, and look again. Before the startup resume, a persisted entry waits as today, through `end_loop`, which keeps a Paused state. If the entry found is deferred, this is not the *Startup* pass, and a later entry may start (one that is not malformed either), mark every deferred entry passed over as user-paused and take that later one. Move the chosen entry to the front, in one save with the marks, and save nothing when there is nothing to change. Then as today: return when it is live, ask the host about a Steam install, `start_or_defer`.

    `start_or_defer`. The deferral test becomes "the entry is deferred": it is surfaced with today's log line and emit, the state is set to Idle, and nothing starts. The offline test loses its `startup || unresumed` condition: any start while offline goes to `hold_offline` instead of failing its run, except in an *Alone* pass, which starts the run and lets `run_element` fail it as today.

    `settled`. A run that was stopped by a pause, did not finish, and whose entry is still queued is a held download: notify it as paused, keep the entry, then call `advance`. A run that finished under a pause is recorded and removed as today, then `advance`. One exception: a `gog-redist` run that finished while its entry gained a dependency the run did not have leaves the entry in place unrecorded, so it runs again. Delete `pause_outlived_its_download`; a pause no longer moves to another download. The quit, exit and superseded branches keep their meaning, except that the last arm of `superseded` always calls `advance`.

    `pause`. Stop the current run, mark the first entry when the user asked, state Paused, emit, publish. If the mark cannot be saved, log it and keep the mark in memory, so the download is not restarted at once. With no run in flight call `advance`; otherwise the run's end does. A user pause does not lift an offline hold.

    `resume` with no name acts on the first entry only: clear its pause and its deferral, lift the offline hold, set `resumed`, `advance`. Add `Command::ResumeEntry { app_name, runner }` to `handle.rs`. In the actor: an unknown entry does nothing; the first entry is the same as `Resume`; any other entry loses its pause and its deferral, is saved, emitted and published, and gets the same `queued` status frame that `enqueue` sends (share that code, and send none while the title is busy). Set `resumed`, then `advance` if nothing is running; the live check makes that safe.

    `cancel` becomes async. Files may be deleted when the entry is the current one or has a `startTime` above 0 (add a reader `start_time` to `element.rs`); the shell's own path checks are unchanged. Mark the app's runs in flight as cancelled. When the entry was the first one and nothing is in flight, `advance`. `Command::Remove`: when the named entry is running, do what a cancel that keeps the files does; otherwise remove it as today, then `advance` if it was the first one and nothing is in flight.

    `connectivity`. Offline while running: stop the run without a user mark and set the hold. Offline otherwise needs nothing, because the offline test in `start_or_defer` holds what is started later; do not set the hold there, or the online edge would log a line that `offline_while_user_paused` and `relaunch_offline_steam_head_deferred` do not have. Online with the hold set: log the existing line, clear the hold, `advance`. It never clears a user pause or a deferral.

    Redistributables, in `add` and `advance`. When the queue already has a `gog-redist` entry, add the new element's missing dependencies to it with `set_dependencies` and queue no second one; do the same when the boot check queues the entry itself again, so that a replacement loses none. An entry counts as needing the redistributables when its runner is `gog`, its platform is Windows in any letter case, and it does not carry the mark below: this can be read from the queue alone, so it also holds after a restart. The mark is a persisted key `needsNoRedist` next to `userPaused`, with its reader and writer in `element.rs`. `add` sets it only when a `gog-redist` entry is already queued and the host answered that this game needs none. Today `add` gets the same `None` in three cases: the lookup was not made (a title that is already queued), the lookup failed (`sized` turns the error into `None`), and nothing is needed. Pass `add` these as three separate outcomes; only the last one sets the mark. When a queued title is queued again, keep the mark of the entry it replaces, and strip the mark from every incoming element as `strip_user_paused` does. Declare `needsNoRedist?: boolean` next to `userPaused` in `src/common/types.ts` and correct the `userPaused` comment there, which says it is only on the queue head. That keeps the recorded elements unchanged.

    `add` starts the queue when the state is not Running or there is no current entry. A re-queued entry keeps a `startTime` above 0 as well as its pause. `head_checked`: if the checked entry was paused or the queue is held meanwhile, call `advance` instead of ending the loop; a deferred entry that is not installed is surfaced through `start_or_defer`. `Startup`: advance whenever the state is not Running, so a paused first entry does not hold the ones behind it. Update the module doc and the field docs to the new rules, and remove the sentences that describe the old one.

    Existing tests that state the old rule and must change with it: `pause_settle_keeps_head`, `persisted_pause`, `only_a_pause_marks_an_element` (it reads the first entry), `a_pause_while_a_steam_head_is_checked_holds`, `a_pause_holds_the_download_behind_a_steam_head_found_installed` and `a_download_that_finished_under_a_user_pause_is_recorded_and_removed`. If any other test turns red, treat it as a fault in the change first.

    **Commit 2: the IPC and the UI.**

    IPC. Reuse the existing channel `resumeCurrentDownload` with two optional arguments, `appName` and `runner`, spelled as in `cancelDownload` plus a 256 limit on the name, and the `optional` marker as in `clearCache`. Both or neither must be given: put the one-argument call, an unknown runner and an empty name in `invalid`. `parse_resume` validates them the way `parse_cancel` does and gives a new `QueueSend::ResumeEntry`. Update the type in `native.ts` to two optional parameters and run `pnpm gen:ipc-contract` for the snapshot and `ipc_contract.rs`; never edit those two by hand. The router table, the preload and the hero card need no change.

    Frontend. Add a pure helper to `status.ts` that takes the element, whether it is current and whether it is a finished row, and answers: is it paused, does it offer Resume, and must removing it ask first. In `index.tsx`, a waiting paused row shows the existing play icon with the existing `queue.label.resume` title and calls `resumeCurrentDownload` with its app name and runner, and shows the existing text of `gamelib:downloadManager.progressPaused` in brackets after the platform. A waiting row that has already started removes through the existing `stopInstallation` question, so its partial files can be kept or deleted. Everything else in the row stays as it is, and no new text is needed. The helper answers for waiting rows only. Leave `classifyDMItemStatus` and its tests alone: the todo `2026-12-27-failed-gog-epic-and-amazon-downloads-say-canceled.md` changes them after this item.
  </action>
  <verify>
    Before commit 1 (the queue actor: `actor.rs`, `element.rs`, `handle.rs`, `tests/`):
    <automated>bash -o pipefail -c 'cd src-tauri && cargo test --locked -p gamelib-downloads 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40'</automated>
    <automated>bash -c 'cd src-tauri && cargo fmt -p gamelib-downloads -- --check'</automated>
    <automated>git diff --quiet ac268dd1d9 -- src-tauri/crates/gamelib-downloads/tests/fixtures</automated>
    Before commit 2 (the IPC and the UI: every other file of this task):
    <automated>bash -o pipefail -c '{ test -f build/renderer/index.html || pnpm exec vite build >/dev/null 2>&1; } && cd src-tauri && cargo test --locked -p gamelib-shell --bin gamelib-shell -- downloads_ native_router ipc_contract 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40'</automated>
    <automated>bash -o pipefail -c 'pnpm check:ipc-contract 2>&1 | tail -5 && npx jest --runTestsByPath src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/status.test.ts src/frontend/screens/DownloadManager/__tests__/downloadManagerLayout.test.ts meta/__tests__/genIpcContract.test.ts meta/__tests__/nativeChannelOwnership.test.ts meta/__tests__/ipcDomainCensus.test.ts 2>&1 | tail -20'</automated>
    <automated>bash -o pipefail -c 'pnpm codecheck 2>&1 | tail -20'</automated>
    <automated>bash -c 'cd src-tauri && cargo fmt -p gamelib-shell -- --check'</automated>
    <automated>npx prettier --check src/common/types/ipc/native.ts src/common/types/ipc/nativeChannels.json src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/status.test.ts</automated>
    The fixtures command is an invariant, so it already passes at HEAD on purpose: no recorded golden may change. Commit 1 writes only Rust, so it has no prettier check. `ipcSchemaSnapshot.json` is prettier-ignored (checked with `--file-info`), so `check:ipc-contract` is its check.
  </verify>
  <done>With `[a, b]`, pausing, cancelling or removing `a` runs `b`. A paused download has its own Resume button and waits its turn after it is pressed. A Steam download from an earlier session starts only after its own Resume. A paused redistributables step holds the games that need it and no others. A download queued offline behind paused ones waits for the connection instead of failing. All new tests pass, only the six named tests changed their expectations, no fixture changed, and the work is in two commits.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: A GOG download that installed nothing is a failure, and the redistributables run only when needed</name>
  <files>src-tauri/crates/gamelib-gog/src/runner.rs, src-tauri/crates/gamelib-gog/src/redist.rs, src-tauri/crates/gamelib-gog/tests/golden_install.rs, src-tauri/src/downloads_host.rs</files>
  <read_first>
    - `src-tauri/crates/gamelib-gog/src/runner.rs`, lines 497-600
    - `src-tauri/crates/gamelib-gog/src/redist.rs`, lines 36-155 and 295-370
    - `src-tauri/crates/gamelib-gog/src/boot/init.rs`, lines 246-300 (the boot check already applies the `__redist` rule)
    - `src-tauri/crates/gamelib-gog/tests/golden_install.rs`, lines 1090-1147 (how a golden's reply is edited)
    - `src-tauri/src/downloads_host.rs`, lines 86-91, 200-208, 689-722, 929-956 and 1649-1690
  </read_first>
  <behavior>
    In `golden_install.rs`, by editing the download reply of `install--darwin--capture-title` and `update--darwin--capture-title`:
    - stderr holds the line `[TASK_EXEC] CRITICAL: Task writer failed` and the exit code is 0: the install answers error, `installed.json` gets no record for the app, no install info is asked for, and the saved resume total stays (as after any failed run). The update answers error and its record is unchanged.
    - the same with `[LINUX] ERROR: Could not fetch game data. Check your connection or auth.`
    - an ordinary stderr with exit 0 is still done (the goldens prove it).
    - a cancelled run whose stderr also holds the line is still an abort.
    Unit tests in `runner.rs` for the text rule: both lines match with CRLF ends and anywhere in the text; the same words inside a longer sentence, or at INFO level, do not; `info`, `import`, `auth` and `launch` runs are never changed.
    Unit tests in `redist.rs` for `covers`: `ISI` and every listed dependency installed is covered; one missing is not; a dependency whose installer path does not start with `__redist` needs nothing; an unknown dependency or one with no installer path is not covered; no `HGLInstalled` list is not covered; with no dependency listed only `ISI` counts.
    Shell (`downloads_host.rs`): a Windows GOG game whose dependencies are covered queues no redistributables; with one missing, or with no readable manifest, it does, and the element carries the dependencies as today.
  </behavior>
  <action>
    One place decides the first part: `run_gogdl` in `runner.rs`. After the run answered and before the existing error text reduction, for the commands `Download`, `Update`, `Repair` and `Redist` only: when the result has neither an abort nor an error, and a stderr line is gogdl's own report of a failed run, set the result's error to a fixed text. Match whole trimmed lines: the logger prefix in square brackets, the level, then the two messages quoted under "Causes found". Keep the two patterns in one small table with a comment that names gogdl 1.3.0, why the exit code is no proof, and that a version bump must check them again. The fixed text says that gogdl reported a failed download, and holds no path and no gogdl output. Because `install.rs`, `update.rs` and `redist.rs` already treat an error correctly, they need no change; do not touch `repair.rs` either, it hands the error on.

    Do not add a check that the manifest file exists after an install. It cannot tell for an update, and the recorded rigs write none.

    In `redist.rs`, add `pub fn covers` over a parsed `RedistManifest` and the list of dependencies. It puts `ISI` first and applies the rule of `redist_check`: only a depot whose installer path starts with `__redist` is installed into the shared folder and must be in `HGLInstalled`; the others go into the game's own folder. What it cannot tell counts as not covered, so the redistributables are queued. A newer build id stays the boot check's business.

    In `downloads_host.rs`, replace the `present` flag of `GogRedist` with the parsed manifest, or none when it is missing or unreadable, read through `read_redist_manifest` and `REDIST_MANIFEST_NAME` under the redist path. `gog_redist_element` answers none when that manifest covers the listed dependencies, and otherwise builds the element as today. This also corrects the case of a folder left behind by a first run that never finished. Update `FakeStores` and the two existing redist tests to the new field.

    `golden_install.rs` is also edited by 261227-hqf, which runs in another wave: add the new tests at the end of the install and update part, change none of the existing ones, and leave `tests/fixtures/golden/install/deltas.json` to that item.

    Log nothing new that holds a path or gogdl's output. The failure is already logged by `install.rs`, `update.rs` and `redist.rs`, now with the fixed text.
  </action>
  <verify>
    <automated>bash -o pipefail -c 'cd src-tauri && cargo test --locked -p gamelib-gog 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -60'</automated>
    <automated>bash -o pipefail -c '{ test -f build/renderer/index.html || pnpm exec vite build >/dev/null 2>&1; } && cd src-tauri && cargo test --locked -p gamelib-shell --bin gamelib-shell -- downloads_host 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -c 'cd src-tauri && cargo fmt -p gamelib-gog -p gamelib-shell -- --check'</automated>
    Only Rust files are written, so there is no prettier check here; `cargo fmt` is the formatter check.
  </verify>
  <done>A gogdl run that reports a failed download is an error whatever its exit code: no install record, an "Installation Failed" toast, and an `error` entry in the history instead of `done`. A second GOG install with the same dependencies queues no redistributables. Every gog golden passes unchanged.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Notifications name the game, for Steam too, and never show an app id</name>
  <files>src-tauri/src/downloads_host.rs, src-tauri/crates/gamelib-downloads/src/notify.rs, src-tauri/crates/gamelib-downloads/src/run.rs, src-tauri/crates/gamelib-downloads/src/actor.rs, src-tauri/crates/gamelib-downloads/tests/regressions.rs, public/locales/en/gamelib.json, meta/i18nCatalogPresenceBaseline.json</files>
  <read_first>
    - `src-tauri/src/downloads_host.rs`, lines 121-149 and 768-772
    - `src-tauri/src/game_native.rs`, lines 774-778 (how a Steam library entry is read elsewhere)
    - `src-tauri/crates/gamelib-downloads/src/run.rs`, lines 28-75 and every use of `self.title`
    - `src-tauri/crates/gamelib-downloads/src/notify.rs`, lines 11-40
    - `src-tauri/crates/gamelib-downloads/src/actor.rs`, `delete_cancelled`
    - `src-tauri/src/safety_dispatch.rs`, lines 585-600 (a Steam library owner over a fake home, in a test)
  </read_first>
  <behavior>
    In `regressions.rs`, with the library title scripted as null in the rig's `games` input and a different title queued with the element:
    - the start toast and the end toast of an install and of an update both use the queued title.
    - with no queued title either, both toasts, the failure dialog and the "files were kept" notice say "A game"; no notification or dialog text holds the app id; one warning line names the runner and the app id.
    - the live library title still wins when there is one (the run goldens prove it).
    In `downloads_host.rs`: a Steam entry in a library owner is found by app id and gives its title; an unknown app id gives none; no owner gives none.
  </behavior>
  <action>
    Fix the lookup first, since it is the cause. Give `InstalledStores::game_info` a `steam` arm that reads the entry from `gamelib_steamlib::dispatch::facade::current()` as `game_native.rs` does. Put the read in a small function that takes the optional owner, and test that function: installing an owner in the process-wide slot would leak into other tests. The two other callers of `game_info` in this file are not affected: `cancel_delete` and `size_text` both return for Steam before they reach it.

    Then use one title rule everywhere in `gamelib-downloads`: the live library title, else the title queued with the element, else a plain text. Write it once in `notify.rs`, as a function that answers the known title or none, and a second that adds the plain text from the catalogue. Use them in `run.rs`, in `process_notification` and in `delete_cancelled`, and delete the three separate fallbacks. When neither title is known, `run_element` writes one warning line saying that neither the library nor the queued download has a title, with the runner and the app id. Log lines may name the app id: keep it as the fallback in the offline line of `run.rs`, so its recorded text does not change.

    Text: key `gamelib:notify.unknownGame`, English "A game". Add it to `public/locales/en/gamelib.json` in key order, then regenerate the presence baseline with `LINT_TRANSLATIONS_WRITE_BASELINE=1 pnpm lint-translations:gamelib`; never edit the baseline by hand, and change no other locale. If a sibling item changed the baseline first, regenerate it instead of merging it.
  </action>
  <verify>
    <automated>bash -o pipefail -c 'cd src-tauri && cargo test --locked -p gamelib-downloads 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40'</automated>
    <automated>bash -o pipefail -c '{ test -f build/renderer/index.html || pnpm exec vite build >/dev/null 2>&1; } && cd src-tauri && cargo test --locked -p gamelib-shell --bin gamelib-shell -- downloads_ 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -20'</automated>
    <automated>bash -o pipefail -c 'pnpm lint-translations:gamelib 2>&1 | tail -3 && pnpm i18n-churn-guard 2>&1 | tail -3 && npx jest --runTestsByPath meta/__tests__/gamelibCatalogParity.test.ts meta/__tests__/lintTranslations.test.ts 2>&1 | tail -10'</automated>
    <automated>bash -c 'cd src-tauri && cargo fmt -p gamelib-downloads -p gamelib-shell -- --check'</automated>
    <automated>npx prettier --check meta/i18nCatalogPresenceBaseline.json</automated>
    <automated>git diff --quiet ac268dd1d9 -- src-tauri/crates/gamelib-downloads/tests/fixtures</automated>
    `public/locales/en/gamelib.json` is prettier-ignored (checked with `--file-info`), so a check there would prove nothing: match its indentation and key order by hand. The fixtures command is the same invariant as in Task 1.
  </verify>
  <done>A Steam install or update toast shows the game's title from its first line on. A title that nobody knows is shown as "A game", and the log says which game it was. No fixture changed.</done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high. No new package, process, network request or stored secret.

## Trust boundaries

| Boundary | Description |
| --- | --- |
| renderer to shell | `resumeCurrentDownload` now carries an app name and a runner |
| gogdl output to GameLib | stderr text decides whether a run failed |
| queue file on disk to the actor | `userPaused`, `needsNoRedist` and `startTime` are read from a user-writable file |

## STRIDE register

| Threat ID | Category | Component | Severity | Disposition | Mitigation |
| --- | --- | --- | --- | --- | --- |
| T-hqe-01 | Tampering | `parse_resume` | medium | mitigate | Strict decode: both arguments or neither, name 1 to 256 characters, one of five runner words. The actor acts only on an entry already in its queue. Tested in the shell and in the contract's `invalid` list |
| T-hqe-02 | Tampering | Delete Files on a paused download that is not current | high | mitigate | Only for a queued entry that matches app and runner and has started, after the user's own choice in the dialog. The path still passes the unchanged checks of `resolve_cancel_folder` and the Steam removal guard in the shell. Tests: never started deletes nothing; another store's download with the same app id is untouched |
| T-hqe-03 | Repudiation | a failed GOG run recorded as an install | medium | mitigate | gogdl's own failure line sets an error whatever the exit code. Fixed text, tested for install and update |
| T-hqe-04 | Information disclosure | new log and error text | low | mitigate | Fixed texts only: no path, no gogdl output, no title in the warning, only runner and app id |
| T-hqe-05 | Denial of service | a download starting while a stopped one still ends | low | accept | Already possible today after a cancel. Per-app live checks still prevent two runs of one title |
| T-hqe-SC | Tampering | package installs | high | mitigate | None are added; `--locked` keeps the lockfile fixed |
</threat_model>

<verification>
1. Every `<verify>` command passes at the end of its task, and the Task 1 crate and shell commands pass again after Task 3.
2. `git diff --stat` against the commit the worktree started from lists only files from `files_modified`: no fixture, no todo file, no `STATE.md` or `ROADMAP.md`, and none of `app_update_native.rs`, `app_update.rs` or `release-tauri.yml`.
3. `pnpm lint 2>&1 | tail -20` and `pnpm find-deadcode 2>&1 | tail -10` pass.
4. In a fresh worktree use a private `CARGO_TARGET_DIR`; one shared between worktrees can run stale test binaries. The shell tests need `build/renderer`, which the commands above build when it is missing.
5. If a sibling merged first and changed `ipcSchemaSnapshot.json`, `ipc_contract.rs` or the presence baseline, run the generator again instead of merging them by hand.
</verification>

## Owed live checks

No live run is part of this plan. On a build with these changes:

**Windows**
1. Two GOG or Epic downloads: pause the running one. The other starts and the paused one sits under Up Next with "(Paused)" and a Resume button. Press Resume: it waits, then runs when the other ends.
2. The same, then remove the paused one with Stop & Keep Files, and once with Delete Files. The partial folder is kept or gone accordingly, and nothing else is touched.
3. Pause a GOG download part way, resume it, and let it finish. If it ends within seconds with nothing installed, it must not be shown as done: the toast says "Installation Failed" and the row in the list says "(Canceled)", which is today's label for a failed GOG, Epic or Amazon download (a separate todo changes it to "(Failed)" with Retry). Please send that run's per-game `install.log`; the one of 11:35:53 for game 1207658777 is also still wanted.
4. Install two Windows GOG games that need the same redistributables. "Galaxy Common Redistributables" runs before the first only.
5. Queue a Windows GOG game that needs the redistributables, with an Epic download behind it, and pause "Galaxy Common Redistributables" while it runs. The Epic download starts and the GOG game does not. Resume the redistributables: they run after the Epic download, then the GOG game.

**macOS**
1. Check 1 above, with one Steam bridge game and one GOG or Epic game.
2. With one download paused by hand and another running, turn Wi-Fi off and on. The running one stops and continues; the paused one stays paused.
3. Pause the only download, turn Wi-Fi off, then queue a second one. The second waits and starts when Wi-Fi is back; the first stays paused.
4. Quit with one paused and one waiting, then start again. The waiting one continues and the paused one stays paused. (A waiting Steam download is offered for resuming and does not start by itself, as before.)
5. Quit with a Steam download waiting, start again, and queue another download. The new one starts; the Steam one stays under Up Next with a Resume button.
6. Pause a Steam download that the Steam client itself runs (not a bridge game), with another download waiting. Note whether both now run at the same time: GameLib starts the next one, but Steam may keep downloading its own.
7. Let Steam games auto-update. The first line of "Update Started" is the game's name.

**Linux** (on the Linux box)
1. Checks 1 and 3 of Windows with a native Linux GOG game.

<success_criteria>
- Pausing, cancelling or removing a download starts the next one that may start, and a resumed one never interrupts another.
- No Steam download from an earlier session starts unasked, no game starts ahead of its paused redistributables, and no download is lost because it was queued offline behind paused ones.
- A GOG run that installed nothing because gogdl gave up counts as failed and records no install.
- No notification title is an app id.
- Each todo has regression tests that fail at `ac268dd1d9`, and no recorded golden changed.
</success_criteria>

<output>
Create `.planning/quick/261227-hqe-downloads-fix-three-todos-in-planning-todos-pending-read-eac/261227-hqe-SUMMARY.md` when done, with the owed live checks copied into it.

The SUMMARY must also say that `2026-12-25-resumed-gog-download-listed-finished-with-nothing-installed.md` stays in `.planning/todos/pending/`: the code defect is fixed, but nobody has confirmed that it caused the 11:35:53 run. The todo can be closed once the operator's Windows `install.log` of that run, or of a new one like it, has been read.
</output>
