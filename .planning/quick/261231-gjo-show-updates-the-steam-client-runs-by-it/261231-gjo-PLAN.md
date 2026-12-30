---
phase: quick-261231-gjo
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  # Task 1
  - src/frontend/screens/DownloadManager/components/SteamManagedItem/steamManagedModel.ts
  - src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/steamManagedModel.test.ts
  - src/frontend/screens/DownloadManager/__tests__/steamManagedSection.test.tsx
  # Task 2
  - src-tauri/crates/gamelib-steampoll/src/client_updates.rs
  - src-tauri/crates/gamelib-steampoll/src/lib.rs
  - src-tauri/crates/gamelib-steampoll/src/constants.rs
  - src-tauri/crates/gamelib-steampoll/src/registry.rs
  - src-tauri/crates/gamelib-steampoll/src/host.rs
  - src-tauri/crates/gamelib-steampoll/src/testing.rs
  - src-tauri/crates/gamelib-steampoll/src/dispatch.rs
  - src-tauri/crates/gamelib-steampoll/src/install_loop.rs
  - src-tauri/crates/gamelib-steampoll/tests/client_updates.rs
  - src-tauri/crates/gamelib-steampoll/tests/contracts.rs
  - src-tauri/crates/gamelib-steamlib/src/sink.rs
  - src-tauri/crates/gamelib-steamlib/tests/native_installed.rs
  - src-tauri/src/steampoll_dispatch.rs
  # Task 3
  - src/common/types/steam.ts
  - src/common/types/ipc/steam.ts
  - src/preload/api/steam.ts
  - src/frontend/state/SteamClientUpdates.ts
  - src/frontend/state/__tests__/SteamClientUpdates.test.ts
  - src/frontend/state/initStateSubscriptions.ts
  - src/frontend/state/__tests__/initStateSubscriptions.test.ts
  - src/frontend/screens/DownloadManager/index.tsx
  - src/frontend/screens/DownloadManager/components/SteamManagedItem/index.tsx
  - src/frontend/screens/DownloadManager/components/SteamManagedItem/SteamManagedItemView.tsx
  - src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/SteamManagedItemView.test.tsx
  - meta/__tests__/ipcDomainCensus.test.ts
  - meta/__tests__/ipcSchemas/queueStorePush.test.ts
  - meta/__tests__/genI18nGateScope.test.ts
  - meta/i18nForkTouchedFiles.json
  - meta/i18nGateScope.json
autonomous: true
requirements: [QUICK-261231-gjo]

estimate:
  tokens: 170000
  raw_tokens: 170000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "R1: An update that Steam started by itself, of a game GameLib lists as installed in Steam's own library, appears under Managed by Steam on the Downloads page within about two checks (10 s), with its progress (D-01)"
    - "R2: An update GameLib handed to Steam appears there too, with the Cancel it has for installs today (D-01)"
    - "R3: A row starts only for an update that is running. A pending, scheduled, queued or paused update starts none; a pause in Steam removes the row and a resume brings it back"
    - "R4: No row outlives Steam: when Steam is not running every watched row is gone at the next check"
    - "R5: The watch only reads. It never asks Steam for anything, sends no game status and shows no toast or system notification, so Play, card labels and the sleep hold are as before (D-02)"
    - "R6: A watched row has no Pause and no Cancel, and says that Steam is where to pause or cancel (D-02)"
    - "R7: One app is never listed twice and never watched while GameLib polls, installs, updates or removes it"
    - "R8: When a watched update finishes, the installed version and size are the new ones and the update badge is gone, without a library refresh"
    - "R9: While Steam updates nothing, a check is one small settings read and one look at the size of Steam's log: no process is started and no manifest is read"
    - "R10: The watch ends with GameLib inside the present poll drain, holds a shutdown registrant only while a check runs, and leaves no nettop behind"
  artifacts:
    - path: "src-tauri/crates/gamelib-steampoll/src/client_updates.rs"
      provides: "The pure decision, the watch loop and the steamClientUpdates snapshot"
      contains: "pub fn decide"
    - path: "src-tauri/crates/gamelib-steampoll/tests/client_updates.rs"
      provides: "The decision table and the loop over a temporary Steam folder in paused time"
      contains: "start_paused"
    - path: "src-tauri/crates/gamelib-steamlib/src/sink.rs"
      provides: "is_native_installed answered from the library owner"
      contains: "fn is_native_installed"
    - path: "src/frontend/state/SteamClientUpdates.ts"
      provides: "The store fed by the push, its payload check, and the badge drop for finished updates"
      contains: "handleSteamClientUpdatesSignal"
    - path: "src/frontend/screens/DownloadManager/components/SteamManagedItem/steamManagedModel.ts"
      provides: "One list of rows from game statuses and watched updates"
      contains: "watched"
  key_links:
    - from: "src-tauri/src/steampoll_dispatch.rs"
      to: "src-tauri/crates/gamelib-steampoll/src/client_updates.rs"
      via: "steampoll_boot starts the watch, steampoll_exit_shutdown ends it through the registry"
      pattern: "client_updates"
    - from: "src-tauri/crates/gamelib-steampoll/src/client_updates.rs"
      to: "src/preload/api/steam.ts"
      via: "the FrontendMessages channel steamClientUpdates"
      pattern: "steamClientUpdates"
    - from: "src/frontend/state/initStateSubscriptions.ts"
      to: "src/frontend/state/SteamClientUpdates.ts"
      via: "window.api.handleSteamClientUpdates(handleSteamClientUpdatesSignal) at boot"
      pattern: "handleSteamClientUpdates"
    - from: "src/frontend/screens/DownloadManager/index.tsx"
      to: "src/frontend/screens/DownloadManager/components/SteamManagedItem/steamManagedModel.ts"
      via: "steamManagedRows(libraryStatus, watched updates, queued Steam apps)"
      pattern: "steamManagedRows"
---

<objective>
Show every update the Steam client is running in the Downloads page's "Managed by Steam" section: the ones Steam starts by itself, and the ones
GameLib handed to Steam. Today the section lists installs only, and GameLib watches Steam only for something it asked Steam to do.

Purpose: GameLib tells the user to press Play when Steam's update is finished, so it must show how far that update is.
Output: a read-only watch in `gamelib-steampoll`, one push channel, one store, and rows for updates in the existing section.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
Read this plan. Nothing else from `.planning/` is needed, and never `.planning/STATE.md`. Do not edit STATE.md or ROADMAP.md, and do not move
the source todo (`.planning/todos/pending/2026-12-30-downloads-does-not-show-an-update-steam-runs.md`): the orchestrator does that.

**Never start GameLib or Steam, and never write under a real Steam folder.** Tests use a temporary folder, scripted processes and fakes.

**Worktree preparation, once.** Paths are relative to the checkout root and every command starts there (cargo in `src-tauri`).
1. `pnpm install` when `node_modules` is missing.
2. `gamelib-shell` compiles only when `build/` exists: run `pnpm exec vite build 2>&1 | tail -5` once.
3. Make empty stand-ins, under the gitignored `build/bin/`, for the files and the folder that `src-tauri/tauri.macos.conf.json` names.
4. The commands below drop any `CARGO_TARGET_DIR`, so the worktree's own `src-tauri/target` is used. Never share one with another worktree.

Never use `git stash`. Commit after each task, only this plan's files. Do not run `graphify update .` in a worktree; say in the SUMMARY that it
is owed in the main checkout. Print only failures and the summary line of a test run.

**Decisions of the operator (2026-12-31), locked.**
- D-01, "Show all of them": while Steam is running, GameLib regularly checks the manifests of the installed Steam games. Any update Steam is
  running appears under the Downloads page's existing "Managed by Steam" section with its progress. Updates started from GameLib (handed to
  Steam by InstallApp) show there too.
- D-02: pausing stays in Steam. No GameLib pause or cancel of Steam's own download.

**What the planner found, settled.**
- *The manifest alone cannot say "running".* Steam's own log on the operator's Mac and the samples of UAT 74 show `StateFlags` 1030 on disk while
  an update runs, while it is paused, and after Steam quit in the middle of it. The running bit (0x100) never reaches the disk. Steam's
  `logs/content_log.txt` does tell them apart: `update started : download a/b` when it runs or resumes, `App update changed : None`,
  `update canceled : Disabled (Suspended)` or `finished update` when it stops, and `Client version:` at every start of Steam.
  `progress.rs` already parses all of these. So a row needs both: the log says it runs now, and the manifest of the installed game agrees.
- *The log is also the cheap gate for D-01's regular check.* Reading a few hundred manifests, or their times, every 5 s would add nothing, because
  without the log no manifest can start a row. The watch therefore reads the new part of the log at every check, and the manifests of the games
  the log names.
- *Steam not running* is asked with `list_steam_client_pids` only when a game could start a row or has one. `None` is "unknown", never "not
  running" (its doc comment).
- *No game status is sent.* The status `updating` turns Play into a stop button, closes the install actions, holds the computer awake and starts
  a library refresh at its end. Play during Steam's own update is useful: Steam then moves that game to the front of its queue. So the watch has
  its own channel and touches none of this.
- *An install handed to Steam* is already listed (`installing` with `managedBySteam`). Nothing to do for it.
- *The words exist.* `gamelib:downloadManager.steamManaged.unavailable`, "Managed by Steam. Pause or cancel it in Steam.", is in all 49 locales
  and unused. No string is added and no locale file changes.
- *No new spawn.* The live percent on macOS uses the present `DownloadMonitor` (nettop through the poll runner, behind its watchdog).

**The snapshot, channel `steamClientUpdates`, one argument.**
`updates` is a list of `{ appName, percent, bytes }`: app id as text, a whole number 0 to 99, and the downloaded amount as `format_file_size`
writes it, left out while the total is unknown. `finished` is a list of app ids that finished since the last snapshot. It is the whole state,
never a change to it. It is sent at every check that has a row, and once more when the last row leaves. A page that reloads is right again at the
next check, so there is no request channel.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: An update handed to Steam is listed under Managed by Steam</name>
  <files>src/frontend/screens/DownloadManager/components/SteamManagedItem/steamManagedModel.ts, src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/steamManagedModel.test.ts, src/frontend/screens/DownloadManager/__tests__/steamManagedSection.test.tsx</files>
  <read_first>
    `steamManagedModel.ts` and its test; `src/frontend/screens/DownloadManager/index.tsx`; `SteamManagedItem/index.tsx`;
    `src/frontend/screens/DownloadManager/__tests__/failedRowWhileQueued.test.tsx` (the pattern for the real page in jsdom).
  </read_first>
  <behavior>
    - `steamManagedRows` keeps a Steam entry that is `updating` with `managedBySteam`, as it keeps `installing`.
    - It still drops `updating` without the flag (GameLib's own update has a queue row), other stores, and every other status.
    - On the real page, a pushed status `updating` with `managedBySteam` for a Steam game shows the section with the game's title, a count of 1
      and an enabled Cancel; when the status goes, the section goes.
  </behavior>
  <action>
    Write the tests first (per D-01). In the model test, the case "skips other runners and non-installing statuses" expects a managed `updating`
    entry to be dropped: move that entry to a new case that expects it, and keep the rest.

    Let the filter accept `installing` and `updating`. Rewrite the file's header comment: it speaks of installs only, and the same holds for an
    update handed to Steam, whose queue element ends at the hand-off while the poll keeps the status and the flag.

    Add `steamManagedSection.test.tsx` for the page, with a Steam game in `steamLibrary` and the status put through
    `useLibraryState.getState().handleGameStatus`. Task 3 extends this file. Nothing else changes: Cancel on such a row stops GameLib's own wait, as
    it does for an install, and `cancelHint` already says that Steam goes on.
  </action>
  <verify>
    <automated>set -o pipefail; npx jest --selectProjects Frontend --runTestsByPath src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/steamManagedModel.test.ts src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/SteamManagedItemView.test.tsx src/frontend/screens/DownloadManager/__tests__/steamManagedSection.test.tsx 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -30</automated>
    <automated>npx prettier --check src/frontend/screens/DownloadManager/components/SteamManagedItem/steamManagedModel.ts src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/steamManagedModel.test.ts src/frontend/screens/DownloadManager/__tests__/steamManagedSection.test.tsx</automated>
    <fails_when>non-zero exit, a named test file that runs 0 tests, a FAIL line, or a file named by prettier</fails_when>
  </verify>
  <done>
    An update GameLib handed to Steam has a row with progress and the Cancel an install has. The page test failed before the change. Committed.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: A read-only watch of the updates Steam runs by itself</name>
  <files>src-tauri/crates/gamelib-steampoll/src/client_updates.rs, src-tauri/crates/gamelib-steampoll/src/lib.rs, src-tauri/crates/gamelib-steampoll/src/constants.rs, src-tauri/crates/gamelib-steampoll/src/registry.rs, src-tauri/crates/gamelib-steampoll/src/host.rs, src-tauri/crates/gamelib-steampoll/src/testing.rs, src-tauri/crates/gamelib-steampoll/src/dispatch.rs, src-tauri/crates/gamelib-steampoll/src/install_loop.rs, src-tauri/crates/gamelib-steampoll/tests/client_updates.rs, src-tauri/crates/gamelib-steampoll/tests/contracts.rs, src-tauri/crates/gamelib-steamlib/src/sink.rs, src-tauri/crates/gamelib-steamlib/tests/native_installed.rs, src-tauri/src/steampoll_dispatch.rs</files>
  <read_first>
    In `src-tauri/crates/gamelib-steampoll/src/`: `running.rs` `RunningPoll::start` (the loop to copy: registration under the state lock, `Delay`,
    the tick raced against the cancel); `monitor.rs` from `read_content_log_tail` to the end, with `scan_log` and its `log_carry`; `progress.rs`
    from `UpdateTracker` to `live_progress`; `update.rs` lines 34-41 and 395-450; `install_loop.rs` lines 136-160 and 670-705; `acf_state.rs`
    `read_acf_state`, `read_acf_update_state`, `is_acf_update_pending`; `adoption.rs` `steam_root`; `dispatch.rs` `Facade` and `build`; `testing.rs`.
    `src-tauri/crates/gamelib-core/src/shutdown.rs`; `src-tauri/crates/gamelib-steamlib/src/groups.rs` `install_platform_for_source`;
    `src-tauri/src/steampoll_dispatch.rs` lines 30-51 and its tests. `Skill("gamelib-conventions")`, the section on the Rust shutdown contract.
  </read_first>
  <behavior>
    The decision, pure (`decide`), first rule that fits:

    | Row now | Facts | Answer |
    | --- | --- | --- |
    | no | not busy, installed, log says running, manifest running, Steam running | start |
    | no | anything else, also when Steam is unknown | nothing |
    | yes | GameLib is busy with the app | end, taken over |
    | yes | no longer an installed native game | end |
    | yes | manifest settled | finish |
    | yes | Steam not running | end |
    | yes | Steam unknown for 12 checks in a row | end |
    | yes | log says running and manifest running | keep |
    | yes | anything else | keep for 2 more checks, then end (paused, cancelled or queued) |

    Running: Fully Installed and `is_update_running`. Settled: Fully Installed, not running, and not `is_acf_update_pending`. Everything else, a
    missing or unreadable manifest too, is neither.

    The loop, over a temporary Steam folder in paused time:
    - log line `update started` plus a manifest at 1030: one row at the next check; the monitor's reading gives percent and bytes.
    - manifest at 1030 and nothing in the log since the last `Client version` line (Steam quit in the middle, or paused days ago): no row.
    - manifest at 6 (pending) with or without an old log: no row, no manifest-only start.
    - pause (`update canceled : Disabled (Suspended)` and `App update changed : None`, manifest stays 1030): the row leaves after the short wait,
      `finished` stays empty, no state event. A new `update started` brings it back.
    - finish, with the manifest at 4 written one check after the log line: `installed` with the new build and size, then `updateDone` completed,
      then one snapshot that holds the app in `finished` and not in `updates`.
    - Steam gone (`pgrep` answers 1): the rows leave at once, an empty snapshot is sent once, and later checks start no process until the log grows.
    - `pgrep` failing: a present row stays, no row starts, and after 12 checks the row leaves.
    - an app with a registered install or uninstall poll, or a native install in flight, or that is not a native install: no row; a present row
      leaves at the next check without a state event and without `finished`.
    - a game Steam is installing for the first time (manifest 1026, not installed in GameLib): no row and no process.
    - two updates in the log at once: two rows; without a reading they show the manifest's and the log's own figures.
    - the percent of a row does not go back while its total is the same, and is never above 99.
    - a log line cut in the middle between two checks is read whole; a log that got shorter is read again from its start; no log means no row.
    - idle: over many checks with a quiet log the scripted runner saw no call.
    - nothing the watch does puts a notification or a game status in the record: the only frontend channel is `steamClientUpdates`, and the only
      programs are the pid probe and the monitor's.
    - an app id of more than 10 digits in the log is ignored.
    - shutdown: `cancel_all_and_wait` returns 0 with a check parked in the pid probe; no monitor is live after it; `held()` is empty between
      checks and names the watch during one; a cancelled shutdown token ends the loop and no further check runs.
    - `start` twice is one task.
    Owner: `is_native_installed` is true for an installed entry whose platform is the host's label, and false for a bottle or bridge install on
    a Mac, an entry that is not installed, and an unknown app.
    Shell: `steampoll_boot` with a facade registers the watch, and `steampoll_exit_shutdown` returns false with it gone.
  </behavior>
  <action>
    Write the decision tests and the loop tests first, in `tests/client_updates.rs`. Build manifests with `write_app_manifest` and log lines in
    the form the tests of `monitor.rs` use.

    **`client_updates.rs`, per D-01 and D-02.** The module comment says what the watch reads, why the log is needed beside the manifest (context
    above), and that it observes only. Contents:

    1. The facts, the row and `decide`, with no I/O, as in the table.
    2. `ClientUpdates`, cheap to clone, built from the `Registry`, the sink, a `DownloadMonitor` of its **own** (a poll that stops its monitor must
       not stop this one, nor the other way round), the platform, a closure that answers the Steam root, and a `Shutdown`. `start()` is
       idempotent and copies `RunningPoll::start`: it registers under a new `PollKind::ClientUpdates` with one fixed key, and a check that runs late
       delays the next. The loop ends on the registry token or on the shutdown token, whichever comes first, and races the body of each check against
       both. A drop guard in the task stops every monitor of the watch, so a cancel, a normal end and a panic all do.
    3. One check. Take a registrant `steam-client-updates` for the length of the check and none outside it; when the shutdown token is cancelled,
       do no check. Ask the root; when it changed, drop the rows quietly and start the log afresh. Read the new part of the log with
       `read_content_log_tail`, carry a cut last line, and feed `parse_content_log_line` and `apply_content_log_event` into the watch's own
       `UpdateTracker`. For each app that is active in the log or has a row, and whose id is 1 to 10 digits, gather the facts in the order of their
       cost: busy (`Registry::is_active` for Install and Uninstall, `native_in_flight`), `is_native_installed`, then the manifest
       (`AcfSource::Native` only). Ask for the pids once per check, and only when an app has passed all of these or a row exists. An empty
       answer also clears the tracker's active apps, so a log that ends in the middle of an update does not cause a probe at every check.
       For a finish, read `read_acf_state` again and apply `StateEvent::Installed` with its facts (source native), await it, then apply
       `StateEvent::UpdateDone` with `completed: true` and await it. If the manifest does not read as installed then, end the row quietly
       instead. Send the snapshot last, so the entry is pushed before the badge goes.
    4. Progress. Start the monitor for a new row after its first snapshot is sent, so that finding the pid does not delay the row, and restart one
       that is not live every `MONITOR_RESTART_TICKS` checks. The reading is `read` on macOS, `read_windows` on Windows with the manifest's
       figures and only while the manifest is running, and none on Linux. Put it through `live_progress` as `update_step` does; with no reading
       use the figures of the log's start line with the manifest's. Stop the monitor of a row that ended.
    5. One Info line per change, never per check: a row began, finished, or ended with its reason in fixed words. App id only: no path, title or
       log text (T-28-04).

    The watch has no way to act on Steam: it is not given `InstallPolls`, and from `update.rs` it takes only `is_update_running` and
    `format_file_size`. `MONITOR_RESTART_TICKS` is private in `install_loop.rs`: make it `pub(crate)`, the only change to that file.

    **Constants**, pinned in `tests/contracts.rs`: `CLIENT_UPDATES_TICK_MS` 5000, `CLIENT_UPDATES_SETTLE_TICKS` 2, `CLIENT_UPDATES_UNKNOWN_TICKS` 12.
    Each comment gives the reason: the cadence of the running poll; Steam writes the manifest just after the log line; a probe that keeps failing
    must not hold a row for ever.

    **The owner seam.** `StateSink::is_native_installed(&self, app_id) -> bool` with a default body of `false`, so the other test sinks and the
    replay CLI need no change. `Owner` answers from the entry it holds: `is_installed` is true and `install.platform` equals
    `host_platform().install_label()`, which is what `install_platform_for_source` writes for a native install and never for a bottle or bridge
    one on a Mac. `RecordingSink` gets a setter beside `set_native_in_flight`.

    **Wiring.** `Facade` gets `client_updates`, built in `build` with a second `DownloadMonitor::new`, `gamelib_core::shutdown::global().clone()`,
    and a root closure: the `defaultSteamPath` setting read fresh, else `discover_default().path` found once, as `adoption.rs` does.
    `steampoll_boot` starts it beside the running poll; its first check comes one tick later, so boot waits for nothing.
    `steampoll_exit_shutdown` needs no wait of its own, because the registry cancel covers the watch; stop its monitors there too, beside
    `polls.stop_all_monitors()`, for a check that overran the bound. Add the module to the design record in `lib.rs` in two or three lines.
  </action>
  <verify>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-steampoll --test client_updates --test contracts 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-steampoll -p gamelib-steampoll-cli -p gamelib-steamlib 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -70)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo test -p gamelib-shell --bin gamelib-shell -- steampoll 2>&1 | grep -E '^test result|FAILED|panicked|^error' | tail -20)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo clippy -p gamelib-steampoll -p gamelib-steampoll-cli -p gamelib-steamlib -p gamelib-shell --all-targets -- -D warnings 2>&1 | tail -20 && cargo fmt -p gamelib-steampoll -p gamelib-steamlib -p gamelib-shell -- --check)</automated>
    <automated>set -o pipefail; (cd src-tauri && env -u CARGO_TARGET_DIR cargo clippy -p gamelib-steampoll --target x86_64-pc-windows-gnu -- -D warnings 2>&1 | tail -20)</automated>
    <automated>set -o pipefail; npx jest --selectProjects Meta --runTestsByPath meta/__tests__/rustSourceRules.test.ts meta/__tests__/tauriShellSource.test.ts meta/__tests__/steamPollChannelParity.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -20</automated>
    <fails_when>non-zero exit, a named test target or filter that runs 0 tests, a FAIL line, or a file named by cargo fmt. If the Windows clippy fails in a file this task did not touch, run it on the base commit and say so in the SUMMARY</fails_when>
  </verify>
  <done>
    With a facade installed, the watch runs from boot, sends a snapshot for each check that has a running update, and ends inside the exit drain.
    Every row of the table and every loop case has a test. No golden or recorded stream changed. Rust has no prettier parser, so there is no
    prettier check. Committed.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: The watched updates on the Downloads page</name>
  <files>src/common/types/steam.ts, src/common/types/ipc/steam.ts, src/preload/api/steam.ts, src/frontend/state/SteamClientUpdates.ts, src/frontend/state/__tests__/SteamClientUpdates.test.ts, src/frontend/state/initStateSubscriptions.ts, src/frontend/state/__tests__/initStateSubscriptions.test.ts, src/frontend/screens/DownloadManager/index.tsx, src/frontend/screens/DownloadManager/components/SteamManagedItem/index.tsx, src/frontend/screens/DownloadManager/components/SteamManagedItem/SteamManagedItemView.tsx, src/frontend/screens/DownloadManager/components/SteamManagedItem/steamManagedModel.ts, src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/steamManagedModel.test.ts, src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/SteamManagedItemView.test.tsx, src/frontend/screens/DownloadManager/__tests__/steamManagedSection.test.tsx, meta/__tests__/ipcDomainCensus.test.ts, meta/__tests__/ipcSchemas/queueStorePush.test.ts, meta/__tests__/genI18nGateScope.test.ts, meta/i18nForkTouchedFiles.json, meta/i18nGateScope.json</files>
  <read_first>
    `src/frontend/state/SteamAdoptionStatus.ts` and its test (the pattern: a store written only by the push, a handler that drops a wrong shape);
    `src/frontend/state/libraryState.ts` `dropGameUpdate`; `src/preload/api/steam.ts` lines 30-62; `src/common/types/ipc/steam.ts` lines 1-50;
    `meta/__tests__/ipcDomainCensus.test.ts` lines 43-90 and every pinned count; `meta/__tests__/genI18nGateScope.test.ts` lines 780-800 and
    1655-1760; the `SteamManagedItem` files.
  </read_first>
  <behavior>
    Store:
    - a snapshot replaces the list; an empty one clears it.
    - each app in `finished` loses its update badge through `dropGameUpdate`, others keep theirs, and `refreshLibrary` is not called.
    - a payload that is no object, or whose `updates` or `finished` is no list, changes nothing. In a good one, an entry with an app id that is
      not 1 to 10 digits, or a percent that is no finite number, is left out and the others stay.
    Model:
    - a watched app gives a row after the status rows, marked as watched, with the snapshot's figures.
    - an app with a status row is not listed a second time; an app in GameLib's queue, current or waiting, is not listed as watched. The queue
      never hides a status row.
    View:
    - without `onCancel` there is no button at all and the note is "Managed by Steam. Pause or cancel it in Steam."; with it, nothing changed.
    Page:
    - a pushed snapshot shows the section with title, percent and bytes, and no button; the next one moves the percent; an empty one removes the
      section; `libraryStatus` stays empty through all of it.
  </behavior>
  <action>
    Write the tests first, then:

    **Channel.** `SteamClientUpdate` and `SteamClientUpdatesPayload` in `src/common/types/steam.ts`, as the context describes the snapshot.
    `steamClientUpdates` in `steamFrontendMessagesArgs`, a tuple of one custom object as its neighbours are, with a comment that names its one
    sender (`client_updates.rs`). `handleSteamClientUpdates` in the preload file with `frontendListenerSlot` and the `@public` comment for knip. Add
    the channel to `NO_REGISTRATION_OWNER` as `steam`, raise the counts that go with it (56 to 57 owner-less) with a line in the present
    style, and add its fixture to `queueStorePush.test.ts`.

    **Store.** `src/frontend/state/SteamClientUpdates.ts` exports `useSteamClientUpdates` and `handleSteamClientUpdatesSignal`. Register the handler
    in `initStateSubscriptions.ts` beside the adoption status one, not when the Downloads page loads: the badge must go when that page was never
    opened. Add it to `MOVED_LISTENERS` in that file's test. The badge goes with the source text `steamClientUpdate`.

    **Rows, per D-01 and D-02.** `steamManagedRows` takes the library status, the watched updates and the app ids of the Steam elements in the
    queue, and answers rows that say whether they are watched. In `index.tsx` of the page, move `queued` above the rows and pass its Steam app
    ids. `SteamManagedItem` calls `hasProgress` for every row (a hook), but a watched row shows the snapshot's figures and passes no `onCancel`.
    `SteamManagedItemView` takes `onCancel` as optional: without it, it leaves out both buttons and uses the key
    `gamelib:downloadManager.steamManaged.unavailable` with its English text as the fallback, in a literal `t()` call. Keep both button elements in the
    source, inside the condition: `themeTokens.test.ts` counts them. After Cancel on a handed-over update, Steam goes on, so the game comes back as a watched
    row with that note. That is the honest result; do not suppress it.

    **Translation gate.** The new state file goes, in sorted place, into `files` of both `meta/i18nForkTouchedFiles.json` and `meta/i18nGateScope.json`
    by hand, with the counts and the dated note in `genI18nGateScope.test.ts` (fork-touched 514 to 515, scope 389 to 390) and the end of
    `generatedBy` in the scope file, as quick 261231-cdj did. Never run the rewriting script. If main has moved, use the counts found there plus one.
  </action>
  <verify>
    <automated>set -o pipefail; npx jest --selectProjects Frontend --runTestsByPath src/frontend/state/__tests__/SteamClientUpdates.test.ts src/frontend/state/__tests__/initStateSubscriptions.test.ts src/frontend/state/__tests__/gameUpdatesFollowAcf.test.ts src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/steamManagedModel.test.ts src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/SteamManagedItemView.test.tsx src/frontend/screens/DownloadManager/__tests__/steamManagedSection.test.tsx src/frontend/screens/DownloadManager/__tests__/downloadManagerLayout.test.ts src/frontend/screens/DownloadManager/__tests__/failedRowWhileQueued.test.tsx src/frontend/components/UI/NavShell/__tests__/themeTokens.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -30</automated>
    <automated>set -o pipefail; npx jest --selectProjects Meta --runTestsByPath meta/__tests__/ipcDomainCensus.test.ts meta/__tests__/ipcSchemas/queueStorePush.test.ts meta/__tests__/genI18nGateScope.test.ts meta/__tests__/hardcodedStringGate.test.ts 2>&1 | grep -E '^(FAIL|PASS) |^Tests:|●' | tail -30</automated>
    <automated>set -o pipefail; pnpm -s codecheck 2>&1 | tail -20 && pnpm -s lint 2>&1 | tail -10 && pnpm -s find-deadcode 2>&1 | tail -10 && pnpm -s check:ipc-contract 2>&1 | tail -5</automated>
    <automated>npx prettier --check src/common/types/steam.ts src/common/types/ipc/steam.ts src/preload/api/steam.ts src/frontend/state/SteamClientUpdates.ts src/frontend/state/__tests__/SteamClientUpdates.test.ts src/frontend/state/initStateSubscriptions.ts src/frontend/state/__tests__/initStateSubscriptions.test.ts src/frontend/screens/DownloadManager/index.tsx src/frontend/screens/DownloadManager/components/SteamManagedItem/index.tsx src/frontend/screens/DownloadManager/components/SteamManagedItem/SteamManagedItemView.tsx src/frontend/screens/DownloadManager/components/SteamManagedItem/steamManagedModel.ts src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/steamManagedModel.test.ts src/frontend/screens/DownloadManager/components/SteamManagedItem/__tests__/SteamManagedItemView.test.tsx src/frontend/screens/DownloadManager/__tests__/steamManagedSection.test.tsx meta/__tests__/ipcDomainCensus.test.ts meta/__tests__/ipcSchemas/queueStorePush.test.ts meta/__tests__/genI18nGateScope.test.ts meta/i18nForkTouchedFiles.json meta/i18nGateScope.json</automated>
    After the commit, once for the whole plan:
    <automated>set -o pipefail; pnpm -s lint-translations 2>&1 | tail -1 && npx jest --selectProjects Frontend Meta Common Preload 2>&1 | grep -E '^FAIL |^Tests:|●' | tail -30</automated>
    <fails_when>non-zero exit, a named test file that runs 0 tests, a FAIL line, a hard failure of lint-translations, or a file named by prettier. If `check:ipc-contract` says the generated file is stale, run `pnpm gen:ipc-contract` and commit `src-tauri/src/ipc_contract.rs` with this task. A Meta test that fails only because this worktree lacks a gitignored download is not this plan's: name it in the SUMMARY</fails_when>
  </verify>
  <done>
    A snapshot pushed by the watch is a row with progress and an honest note, never a second row, and a finished update takes its badge with it. No
    locale file changed. Committed.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam's files to GameLib | `content_log.txt`, `libraryfolders.vdf` and the manifests are written by another program and may be cut, huge, rotated or wrong |
| shell to renderer | the `steamClientUpdates` payload decides what is listed and which badge is removed |
| GameLib to the running Steam client | the watch must not cross it: it reads and never asks |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-gjo-01 | Tampering | app id from the log used in a manifest path | medium | mitigate | 1 to 10 digits checked before use, and `read_acf_update_state` refuses a non-numeric id; tested |
| T-gjo-02 | Denial of service | a very long log or one that grows fast | medium | mitigate | At most 256 KiB per check (`read_content_log_tail`), one check at a time, a late check delays the next |
| T-gjo-03 | Denial of service | a process started every 5 s for ever | medium | mitigate | The pid probe runs only for an app that passed the log, owner and manifest facts; "not running" clears the tracker; the idle test counts calls |
| T-gjo-04 | Denial of service | exit held open, or nettop left behind | high | mitigate | Registry cancel and shutdown token both end the loop, each check is raced against them, a drop guard stops the monitors, and the monitor's child keeps its own watchdog; the parked-probe test pins it |
| T-gjo-05 | Elevation of privilege | the watch changing something in Steam | high | mitigate | It is given no poll handle and no helper; a test pins the only channel and the only programs it uses |
| T-gjo-06 | Spoofing | a stale row that claims Steam is updating | medium | mitigate | Log, manifest and a live Steam are all needed to start; the settle and unknown limits end a row that lost one of them |
| T-gjo-07 | Tampering | a wrong payload in the renderer | low | mitigate | The handler drops a wrong shape and wrong entries; React escapes the text |
| T-gjo-08 | Information disclosure | the watch's log lines | low | mitigate | App id and fixed words only (T-28-04) |
| T-gjo-SC | Tampering | npm/pip/cargo installs | high | mitigate | This plan adds no package |
</threat_model>

<verification>
- R1 to R10 are each pinned by a test named in the tasks, except the parts that need a real Steam client, below.
- `git diff` of the plan touches no file under `public/locales/`, no golden, and neither `STATE.md` nor `ROADMAP.md`.
- **Owed live check, not blocking.** It needs a real Steam client, so the executor cannot do it. The SUMMARY lists it, and the orchestrator records
  it in a pending todo (`ready: live-gate`), macOS first; Windows and Linux are unproven.
  1. An update Steam starts by itself shows on the Downloads page within about 10 s, and its percent moves.
  2. Pausing it in Steam removes the row within about 20 s; resuming brings it back.
  3. Quitting Steam in the middle removes the row within about 10 s.
  4. While the row is there, Play on that game works as before.
  5. When it finishes, the row and the update badge go, the game page shows the new version, and there is no toast or notification.
  6. An update started from GameLib and handed to Steam shows with a Cancel. After Cancel, the game comes back with the note and no button.
  7. GameLib started in the middle of a Steam update shows the row. The percent may be too low (limits below).
  8. Quitting GameLib with a row up leaves no `nettop`, and `gamelib.log` names nothing still running at the exit deadline.
</verification>

<success_criteria>
- All ten truths of `must_haves` hold and the commands of the three tasks pass.
- Three commits, each of which builds and passes on its own.
- The SUMMARY names these limits:
  - The percent counts from the moment the watch attached. When GameLib starts in the middle of an update, what was downloaded before that is known
    only as far as Steam's log line or manifest says.
  - On Linux, and while Steam runs two updates at once, the percent comes from the manifest and the log, which Steam writes seldom.
  - An update that starts and ends between two checks never has a row. The game's version is then read at the next window focus, as today.
  - Without a readable `content_log.txt` nothing is shown, because the manifest cannot tell a running update from a paused one.
- The SUMMARY says that `graphify update .` is owed in the main checkout.
</success_criteria>

<output>
Create `.planning/quick/261231-gjo-show-updates-the-steam-client-runs-by-it/261231-gjo-SUMMARY.md` when done
</output>
