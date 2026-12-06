---
phase: quick-261206-shw
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
  - .planning/todos/pending/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md
  - .planning/todos/completed/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md
files_deleted:
  - .planning/todos/pending/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md
autonomous: true
requirements: ["quick:261206-shw"]

estimate:
  tokens: 110000
  raw_tokens: 110000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A game launched without Steam whose install folder declares the Paradox Launcher (a `launcher-settings.json` at the install root with string `gameId` and `exePath`) is followed into that launcher on macOS. While a process under `~/Library/Application Support/Paradox Interactive/` that started at or after the launch process runs, the game stays `playing`, past the 90 s start window. The game binary the launcher later starts from the install folder is followed too. One `done` is sent only when the launcher, the game and the RunningAppID claim are all gone"
    - "For a game that declares the launcher, an early exit (under 15 s) pushes no needs-Steam notice at the exit. The notice is dropped when the follow sees any successor (launcher, install-folder pid or RunningAppID claim) inside the start window. It is pushed once, before the follow's `done`, only when the window ends with none"
    - "A launcher process that started before the launch process (an earlier stamp: a Paradox Launcher already open for another game) is never a successor. Neither is a process that only names the root in its arguments, a process in a sibling folder such as `Paradox Interactive Old/`, or anything when the game declares no launcher"
    - "A game that declares no launcher behaves exactly as before: the notice comes at the exit, one `ps` per look, nothing under the Paradox root is looked at. All 12 existing `launch_handoff` tests pass unchanged, and the `direct_launch`, `launch_watch` and `stop` golden fixtures are byte-identical to 05f47e16f, with no new `deltas.json` entry"
    - "Stop during a launcher follow cancels it and sends one `done`. It signals only stamped pids under the install folder and never the launcher. The Stop kill set is unchanged"
    - "The new log lines give the launcher's name, appIds and counts only, never the root path or an argv"
    - "The 90.2-39 todo is in `.planning/todos/completed/` with its frontmatter unchanged and a Resolution note"
  artifacts:
    - path: src-tauri/crates/gamelib-steamlaunch/src/watch.rs
      provides: "`LauncherRoot` and `Handoff` (launcher, after_stamp, on_no_successor); `start_follow` takes a `Handoff`; the follow loop scans the launcher root (stamp-filtered) when the claim and the folder show nothing, and pushes the owed notice only at WindowEnded"
    - path: src-tauri/crates/gamelib-steamlaunch/src/direct.rs
      provides: "The known-launcher table (one Paradox entry, darwin), a pure `launcher-settings.json` parser and a declared-launcher lookup, the leader's start stamp passed to the exit callback, and the deferred needs-Steam notice"
    - path: src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
      provides: "A world extended with time-scripted processes and a readable `launcher-settings.json`. Has the tracer test and four edge tests (already-running launcher, undeclared app, Stop boundary, late exit)"
    - path: .planning/todos/completed/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md
      provides: "The closed todo with its Resolution"
  key_links:
    - from: src-tauri/crates/gamelib-steamlaunch/src/direct.rs
      to: src-tauri/crates/gamelib-steamlaunch/src/watch.rs
      via: "the `launch_mac_native_without_steam` exit callback builds a `Handoff` (declared launcher, the leader's `GameStarted.stamp`, the owed `report_early_exit` closure) and passes it to `watch::start_follow`"
    - from: src-tauri/crates/gamelib-steamlaunch/src/watch.rs
      to: src-tauri/crates/gamelib-steamlaunch/src/procscan.rs
      via: "the follow calls the unchanged `procscan::pids_running_from_folder_within` a second time, over the launcher root, and keeps the pids whose stamp is at least `after_stamp`"
    - from: src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
      to: src-tauri/crates/gamelib-steamlaunch/src/direct.rs
      via: "the tests drive `direct::launch_mac_native_without_steam` and the stored exit callback over the scripted world"
---

<objective>
Make "Launch without Steam" follow a game that hands over to a launcher outside its install folder.
Stellaris 281990 is the case: `dowser` exits 3.3 s after start, then the Paradox bootstrapper and the
Paradox Launcher run from `~/Library/Application Support/Paradox Interactive/`. The follow
(`watch::start_follow`, 90.2-34) looks only under the install folder. So GameLib shows Play while the
launcher and the game run, the follow ends "no successor within the start window" after 90 s, and the
early exit pushes a false `direct-launch-needs-steam` notice. This is G-90.2-4-WATCH, item 4 of the
90.2-39 gap re-run.

Purpose: playing and Stop hold for the whole hand-off, and the needs-Steam notice is true when it is shown.
Output: the follow and the notice decision in `gamelib-steamlaunch`, five new integration tests and one
unit test, and the closed todo.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md

Do not read every 90.2 SUMMARY. The one design input is 90.2-34. Read only the frontmatter and the
"What was built" bullets of
`.planning/phases/90.2-steam-launch-mac-steam-adoption-and-the-router/90.2-34-SUMMARY.md`, if you need
more than this plan says.

Load `Skill("gamelib-conventions")`, the Rust shutdown contract section only. The follow already holds a
`steamlaunch-watch` Registrant and naps in `CANCEL_SLICE` slices (D-19). The one new spawn is a second
bounded `ps` helper through the existing `procscan` path. Nothing is added to the exit path.

## Concurrency (read before any git command)

Another Claude session commits to main while it holds uncommitted work. At plan time that work included
`src-tauri/crates/gamelib-steamlaunch/src/enrich.rs`, which is modified, and a STAGED deletion plus an
untracked replacement under `src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/enrich/`.
Never touch, stage or commit those paths. Commit only with explicit pathspecs
(`git commit -m "<msg>" -- <path> <path>`, which commits only the named paths whatever else is staged).
Never `git add -A`, `git add .`, a bare `git commit`, or `gsd_run query commit` without `--files`.
If a build or test failure is confined to `enrich.rs` or `golden_enrich`, it is the other session's
work. Record it in the SUMMARY and do not fix it.

## Design decision: how a launcher successor is recognised (four options weighed)

1. Argv naming the install path. Rejected. The Paradox processes were never captured, so their argv is
   unknown, and the brief forbids depending on it without a live capture.
2. The parent chain (ppid). Rejected. `dowser` has exited by the time the follow looks, so its children
   have been reparented to launchd (ppid 1). A LaunchServices open has ppid 1 from the start. The chain
   is gone before the first look.
3. A LaunchServices relationship. Rejected. No API ties a launched app to its opener after the fact.
4. **Chosen: a launcher root that the game's own files declare, plus a start-time rule.** The
   declaration is Paradox's `launcher-settings.json` at the install root. A process counts as a
   successor when its argv[0] (or its resolved executable, through procscan's existing lsof rule) is
   under the root, and its start stamp is at least the launch process's stamp. The stamp is safe to
   compare because both come from the same source, `gamelib_proc::probe::start_time` (the leader's
   through `GameStarted.stamp`, the candidates through `StampedKill::stamp_of`), so the units match on
   every OS. The root and the stamp rule together keep unrelated processes out. The rule does not
   depend on argv content beyond the executable path.

## Evidence gathered at plan time (read-only, 2026-12-06)

- Paradox's own logs, `~/Library/Application Support/Paradox Interactive/launcher-v2/logs/`:
  - `launcher-dowser.log` 20:22:04 to 20:22:06. `executableDir` is the Stellaris install folder. "Searching
    for latest installed version at ~/Library/Application Support/Paradox Interactive", then "Latest
    installed version of the Launcher found: 2026.15".
  - `launcher-bootstrapper.log` 20:22:06. "Bootstrapper version: 2024.2", reading launcher versions in
    that same folder.
- On disk: `bootstrapper-v2` is a file directly in that folder, and the launcher is
  `launcher-v2.2026.15/Paradox Launcher.app` under it. So every process after `dowser` runs from under
  one root and starts after `dowser`.
- Stellaris's `launcher-settings.json` has these keys: gameId, version, modsCompatibilityVersion,
  rawVersion, distPlatform, gameDataPath, themeFile, browserDlcUrl, exePath, exeArgs,
  ingameSettingsLayoutPath, alternativeExecutables. It names no launcher path, so the root comes from
  the table.
- Not captured: the `ps` argv of those processes. The rule assumes argv[0] is the absolute executable
  path, which is the norm for LaunchServices and exec. If it is not (for example, App Translocation),
  the follow falls back to today's install-folder look, and the notice is pushed at the window end
  instead of at the exit. The live proof is item 4 of
  `.planning/phases/90.2-steam-launch-mac-steam-adoption-and-the-router/90.2-GAP-HUMAN-UAT.md`, re-run on
  the next signed gap build. It is not part of this quick task.

## Interfaces the executor works with (read the source, do not re-derive)

- `watch::start_follow(ctx: &LaunchCtx, host: &WatchHost, app_id: &str, install_folder: &str, kind: FollowKind, opts: WatchOptions) -> WatchStart`, called only from `direct.rs`.
- `Watch::run_follow(self: Arc<Self>, registrant, folder, kind)` and `Watch::follow(&self, folder, kind) -> FollowEnd`. `FollowEnd::WindowEnded` is the early window ending with nothing seen.
- `procscan::pids_running_from_folder_within(ctx, facts: &dyn ProcFacts, folder: &str, bound: Option<Duration>) -> Result<Vec<StampedPid>, String>` (`StampedPid { pid, stamp }`). It excludes args-only mentions, sibling folders, Steam helpers and self pids, and resolves a relative argv[0]. Leave it unchanged.
- `DirectGames::start(..) -> Result<GameStarted, String>`, `GameStarted { pid: u32, stamp: Option<u64> }`.
- `report_early_exit(ctx, host: &DirectHost, app_id, elapsed_ms)` logs the early-exit line and pushes `direct-launch-needs-steam`.
- `Files::read(path, max_len) -> Result<Vec<u8>, String>` (`Err` when over `max_len`); `LaunchPaths.home: PathBuf`.

## Source coverage

| Source item (brief) | Covered by |
|---|---|
| The follow recognises a launcher successor started after the launch | Task 1 |
| ...plus the game binary it later starts from the install folder | Task 1 (the tracer's game starts after the window) |
| The early-exit notice decision recognises it; no false notice when a successor is found | Task 1, with the window-end notice pinned in Task 2 |
| Must not match unrelated processes | Task 1 (root plus stamp), Task 2 tests (a), (b) |
| Prefer a mechanism robust without argv; weigh the options | Design decision above |
| Goldens unchanged (or amended with recorded deltas) | Task 2 gate: unchanged, no deltas |
| Close the 90.2-39 todo with a resolution note | Task 3 |
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: End-to-end "Stellaris hands over to the Paradox Launcher": playing holds through the launcher and the game it starts, with no needs-Steam notice</name>
  <files>src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs, src-tauri/crates/gamelib-steamlaunch/src/watch.rs, src-tauri/crates/gamelib-steamlaunch/src/direct.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlaunch/src/watch.rs lines 580-720 (FollowKind, FollowEnd, start_follow) and 1078-1205 (run_follow, send_follow_done, follow)
    - src-tauri/crates/gamelib-steamlaunch/src/direct.rs lines 296-395 (DirectRun, DirectExit, DirectGames, DirectHost, FollowHost) and 915-1050 (push_notice, report_early_exit, launch_mac_native_without_steam)
    - src-tauri/crates/gamelib-steamlaunch/src/procscan.rs lines 560-600 (pids_running_from_folder_within)
    - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs lines 1-15 (module doc), 56-64 (folder_of, stamp), 105-172 (World), 266-330 (Frontend, ps spawn, StampedKill), 380-440 (Files, DirectGames), 512-665 (ctx, quick, rig, Rig helpers) and 692-712 (the existing Stellaris-shaped test)
  </read_first>
  <behavior>
    - New test `direct_launch_handed_to_its_declared_launcher_follows_it_and_pushes_no_notice` (appId 910020; `quick()` options: a 200 ms poll and a 3 s window). The world declares the Paradox launcher. Pids and times count from the world's start:
      - the bootstrapper, pid 5001, from 3300 to 4000 ms
      - the Paradox Launcher, pid 5000, from 3500 to 9000 ms
      - the game, pid 5088, under the install folder (`{folder}/stellaris.app/Contents/MacOS/stellaris`), from 7000 to 8500 ms
      - the leader exits on its own at 3300 ms
    - Right after the exit, `notices()` is 0.
    - After the follow leaves the registry:
      - statuses are exactly `["playing", "done"]`
      - `notices()` is 0
      - nothing was signalled
      - the world's clock reads at least 9000 ms past its start. The follow outlived the 3 s window, which ends at 6300 ms, and followed a game that started after it
    - The captured lines for 910020 include one that names "Paradox Launcher" and says "following", and one that says the needs-Steam notice is dropped. No line contains the Paradox root path.
    - RED: with only the test-side edits in place, this test fails (old code: `done` near 6300 ms and one notice at the exit). The 12 existing tests still pass.
  </behavior>
  <action>
    The tracer path is one entry point, `direct::launch_mac_native_without_steam`, wired through the exit callback, the follow and the process scan to the status frames. Follow the RED, GREEN, refactor order. Commit the test-side edits first as `test(quick-261206-shw): ...` (pathspec: launch_handoff.rs only). Commit the src edits as `fix(quick-261206-shw): ...` (pathspec: watch.rs, direct.rs, launch_handoff.rs).

    Test world (launch_handoff.rs):
    - Add a time-scripted process table to `World`: entries of pid, argv text, from_ms and until_ms, relative to the world's starting clock value (1_800_000_000_000). The `ps` spawn appends a line `{pid} {argv}` for every entry with from_ms at or before the elapsed time and the elapsed time before until_ms. This is in addition to the call-indexed folder script, so the existing tests are untouched.
    - Push every scripted pid into `alive`, so its stamp (`stamp(pid)` = 1_000_000 + pid) is readable. That makes pid 3000 earlier than the leader (pid 4000, stamp 1_004_000) and pid 5000 or above later.
    - Add an optional `launcher-settings.json` body. `Files::read` returns it for `{folder}/launcher-settings.json` and keeps `Err("world:files")` for every other path.
    - Add constants. `PARADOX_ROOT` is `/nonexistent-home/Library/Application Support/Paradox Interactive` (the ctx's home is `/nonexistent-home`). `PARADOX_LAUNCHER` is that root plus `/launcher-v2.2026.15/Paradox Launcher.app/Contents/MacOS/Paradox Launcher`. `PARADOX_BOOTSTRAPPER` is the root plus `/bootstrapper-v2`.
    - Add a Stellaris-shaped settings body with string `gameId`, `distPlatform` and `exePath` keys.
    - Add Rig helpers to declare the launcher and to script a timed process.
    - Update the module doc to mention the time-scripted table.
    - Write the behavior-block test.

    watch.rs:
    - Add `pub struct LauncherRoot { name: &'static str, root: String }`.
    - Add `pub struct Handoff`, with a `Default` that means "no launcher, no stamp, no owed notice". Fields:
      - `launcher: Option<LauncherRoot>`
      - `after_stamp: Option<u64>`
      - `on_no_successor: Option<Box<dyn FnOnce() + Send + 'static>>`
    - `start_follow` takes a trailing `handoff: Handoff` and moves it into the follow thread (pass it through `run_follow`, not through the `Watch` struct, so the Steam watch's `start_watch` path is untouched).
    - When a launcher is declared, `run_follow` logs one extra line after its start line, naming the launcher (for example "also looking for the Paradox Launcher's processes started after the launch").
    - In `follow`, per look and in this order:
      1. The poller claim.
      2. If no claim, the install-folder scan, unchanged.
      3. Only when the claim is false, the folder scan found none, and both `launcher` and `after_stamp` are set: a second `procscan::pids_running_from_folder_within` over `launcher.root` with the same ps bound. Keep the pids whose stamp is at least `after_stamp`.
    - A failed launcher scan counts as a failed look, exactly as a failed folder scan does.
    - "Seen" is the claim, folder pids or kept launcher pids. Track the seen source (claim, folder or launcher) and log only when it changes:
      - keep the existing claim and folder lines verbatim
      - the new launcher line is "SteamGame.follow: appId N: the Paradox Launcher took the launch over (K process(es) started after the launch); following", with the name taken from `LauncherRoot.name` and no path
    - `gone` counting and the end reasons are unchanged. The end is `ClaimEnded` when the last source was the claim, else `Gone`.
    - When a notice is owed (`on_no_successor` is Some) and the first sighting happens, log once "SteamGame.follow: appId N: a successor took the launch over; no needs-Steam notice".
    - In `run_follow`, call `on_no_successor` only when the end is `FollowEnd::WindowEnded`, and before `send_follow_done`, so the order is notice, then `done`, as in the 14999 ms golden. On every other end (seen, cancelled by Stop, exit, panic) drop it uncalled.
    - Update the `start_follow` doc comment to describe the launcher root, the stamp rule and the owed notice.

    direct.rs:
    - Add a known-launcher table with one entry. Name "Paradox Launcher", platform `darwin`, marker `launcher-settings.json` at the install root, root `<ctx.paths.home>/Library/Application Support/Paradox Interactive` (built with `Path::join`, text through `path_text`).
    - Add a pure parser `launcher_settings_declare(bytes) -> bool`: true only for a JSON object whose `gameId` and `exePath` are both strings.
    - Add a pure core that takes platform, home and the optional settings bytes and returns `Option<LauncherRoot>`.
    - Add a wrapper that reads the marker with `ctx.files.read(.., 64 * 1024)`, any `Err` meaning none.
    - Nothing in the file is used as a path. The root is fixed by the table.
    - In `launch_mac_native_without_steam`, share the leader's `GameStarted.stamp` with the exit callback through an `Arc<Mutex<Option<u64>>>` or `OnceLock`. Set it in the `Ok` branch before `drop(announced)`. The callback reads it after the gate, so the read is race-free.
    - In the exit callback's follow branch (a follow host is present and the leader was not killed by GameLib), compute the declared launcher there.
      - If a launcher is declared but the stamp is None, log once that only the install folder is followed, and drop the launcher, because the stamp rule cannot keep unrelated processes out without it.
      - Defer the notice when the exit is early, a launcher is declared and the stamp is known. In that case:
        - do not call `report_early_exit` at the exit
        - log "launch without Steam: appId N: it declares the Paradox Launcher; the needs-Steam notice waits for the follow"
        - pass a closure that calls `report_early_exit` with the original elapsed ms as `on_no_successor`
      - Otherwise keep today's order exactly: the notice is pushed before `start_follow`, which keeps the goldens byte-identical.
      - If `start_follow` returns anything but `Started`, send `done` as today and, when the notice was deferred, push it then via `report_early_exit`.
      - Late exits pass the launcher and the stamp too, with no notice.
    - Update the doc comment of `launch_mac_native_without_steam` and the in-callback comment.

    Do not change Stop (`stop.rs`), `procscan.rs`, `ctx.rs`, `play.rs`, the shell, or `DirectHost`'s fields (the shell builds `DirectHost` literally).
  </action>
  <reversibility rating="reversible">A table entry and an extra look inside the follow. Removing the entry restores today's behaviour, and no stored data or wire shape changes.</reversibility>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamlaunch --test launch_handoff 2>&1 | grep -E '^test result|FAILED|panicked' | tail -20   # RED (test edits only): EXPECT 1 failed (the new tracer test), 12 passed. GREEN: EXPECT `13 passed; 0 failed` [HEAD=12 passed, 0 failed]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-steamlaunch/src/watch.rs | grep -c 'pub struct Handoff'   # [HEAD=0 EXPECT==1]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-steamlaunch/src/direct.rs | grep -c 'launcher-settings.json'   # [HEAD=0 EXPECT>=1: the table's marker in code, not only in a doc comment]</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlaunch --check   # [HEAD=exit 0 EXPECT exit 0]. Formatter note: prettier has no parser for .rs (`npx prettier --file-info` reports `"inferredParser": null` for watch.rs, direct.rs and launch_handoff.rs, measured at plan time), so cargo fmt is this task's formatter check and no prettier check is written</automated>
  </verify>
  <done>The tracer test passes alongside the 12 existing ones. A declared launcher started after the launch keeps the game playing past the start window, through the game it starts, to one `done`, with no needs-Steam notice. Both commits are made with explicit pathspecs.</done>
</task>

<task type="auto">
  <name>Task 2: Pin the edges (an already-open launcher, an undeclared game, Stop, a late exit) and prove nothing else moved</name>
  <files>src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs, src-tauri/crates/gamelib-steamlaunch/src/direct.rs, src-tauri/crates/gamelib-steamlaunch/src/watch.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs: the tracer test and world additions from Task 1, and the existing `stop_during_a_follow_kills_the_successor_and_sends_one_done` (around line 788) for the Stop call shape
    - src-tauri/crates/gamelib-steamlaunch/src/direct.rs: the unit `mod tests` at the end of the file
  </read_first>
  <action>
    Rule 1 for these tests: write them over Task 1's code. Several pin rules that Task 1 already implements, so a first-run pass is expected. Record which ones passed first time in the SUMMARY. If one fails, fix the code, not the test, unless the test contradicts a must-have truth.

    If the World does not already keep one ordered record of every emitted channel (status frames included), add one, so that "notice before done" can be asserted.

    Add these tests to launch_handoff.rs:

    (a) `an_already_running_launcher_is_not_a_successor_and_the_notice_waits_for_the_window` (910021, launcher declared).
    - Timed processes:
      - `PARADOX_LAUNCHER` as pid 3000 for the whole run. Its stamp is before the leader's.
      - pid 5100, `/usr/bin/tail -f` naming a log under `PARADOX_ROOT` (an args-only mention), from 3400 ms.
      - pid 5200, an executable under `/nonexistent-home/Library/Application Support/Paradox Interactive Old/` (a sibling folder), from 3400 ms.
    - The leader exits early at 3300 ms.
    - Assert:
      - 0 notices right after the exit
      - the follow ran for at least the 3 s window
      - statuses are `["playing", "done"]`
      - exactly 1 notice, and it was emitted before the `done`
      - no "took the launch over" line for 910021

    (b) `an_app_that_declares_no_launcher_ignores_the_launcher_folder` (910022, no declaration).
    - `PARADOX_LAUNCHER` runs as pid 5000 from 3400 ms, with a stamp after the leader's.
    - The leader exits early at 3300 ms.
    - Assert:
      - 1 notice right after the exit (today's timing)
      - the follow ends at the window with `["playing", "done"]`
      - no line for 910022 mentions "Paradox Launcher"

    (c) `stop_during_a_launcher_follow_ends_it_and_signals_only_the_install_folder` (910023, launcher declared).
    - Timed processes: the launcher as pid 5000 from 3400 ms, and the game under the folder as pid 5088 from 4000 ms, both until the end.
    - The leader exits at 3300 ms.
    - Wait until the follow has picked the game up. A line check or `wait_scans` works.
    - Call `stop::stop_native(.., StopPhase::AfterBridge)`.
    - Assert:
      - `done_sent`
      - statuses are `["playing", "done"]`
      - signals are exactly `[(5088, "term")]` and the launcher was never signalled. This is the unchanged boundary: Stop never signals outside the install folder
      - 0 notices

    (d) `a_late_exit_with_its_launcher_still_open_keeps_following_it` (910024, launcher declared).
    - The launcher runs as pid 5000 from 1000 to 26000 ms.
    - The leader exits at 20000 ms, which is late.
    - Assert:
      - the confirm look picks up the launcher
      - `done` comes only after 26000 ms
      - 0 notices

    (e) In the tracer test from Task 1 or in (c), assert that no captured line for the appId contains `PARADOX_ROOT`. The new lines carry names and counts only.

    Add to direct.rs's unit tests: `launcher_settings_declare_the_paradox_launcher`.
    - The parser is true for the Stellaris key shape.
    - The parser is false for:
      - a missing `exePath`
      - a non-string `exePath`
      - a JSON array
      - non-JSON bytes
      - empty bytes
    - The platform core returns None for `linux` and `win32` and returns the root for `darwin`.

    Commit as `test(quick-261206-shw): ...`, with a pathspec of only the files changed. Also commit any code fix as its own `fix(...)`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamlaunch --test launch_handoff --test golden_direct_launch --test golden_launch_watch --test golden_stop --test golden_launch 2>&1 | grep -E '^test result|FAILED|panicked' | tail -20   # EXPECT launch_handoff `17 passed; 0 failed` and the four golden binaries `ok`, 0 failed [HEAD=launch_handoff 12 passed]</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamlaunch --lib 2>&1 | grep -E '^test result|FAILED|panicked' | tail -5   # EXPECT ok, 0 failed, including launcher_settings_declare_the_paradox_launcher</automated>
    <automated>git diff --quiet 05f47e16f -- src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/direct_launch/ src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/launch_watch/ src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/   # [HEAD=exit 0 EXPECT exit 0]: no golden amended and no deltas.json entry added. Diffed against the plan-time base 05f47e16f, so the gate still holds after the task's own commits</automated>
    <automated>cd src-tauri && cargo clippy -j 2 -p gamelib-steamlaunch --all-targets -- -D warnings 2>&1 | grep -E '^(error|warning)' | sort | uniq -c | tail -20   # EXPECT empty. Record the step-0 output before Task 1. A finding in enrich.rs is the other session's uncommitted work: record it, do not fix it</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamlaunch --no-fail-fast 2>&1 | grep -E '^test result|FAILED|panicked' | tail -40   # EXPECT every `test result: ok`. A failure confined to golden_enrich is the other session's (see Concurrency); record it with its name</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlaunch --check   # [HEAD=exit 0 EXPECT exit 0]; no prettier check (.rs has no prettier parser, measured)</automated>
  </verify>
  <done>Five hand-off tests pin the behaviour: an already-open launcher, args-only and sibling-folder processes, and an undeclared game are never successors; a declared game with nothing found gets exactly one notice before its `done`; Stop signals only the install folder; a late exit keeps following an open launcher. The parser unit test passes, the goldens are byte-identical to 05f47e16f, and clippy and fmt are clean.</done>
</task>

<task type="auto">
  <name>Task 3: Close the 90.2-39 hand-off todo with a resolution note</name>
  <files>.planning/todos/pending/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md, .planning/todos/completed/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md</files>
  <read_first>
    - .planning/todos/pending/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md (whole file; the frontmatter is lines 1-11)
  </read_first>
  <action>
    `git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/`. Leave its frontmatter byte-identical. `completed/` is exempt from the triage gate, so the `ready: live-gate` value stays as filed.

    Append a section headed `## Resolution 2026-12-06: fixed in code (quick task 261206-shw); the live re-run is owed by 90.2-GAP-HUMAN-UAT item 4`. Write plain prose in the file's own wrap width. Cover:
    - What changed. The follow now recognises a launcher the game's own files declare: Paradox's `launcher-settings.json` maps to `~/Library/Application Support/Paradox Interactive/`, on macOS. A process there counts when it started at or after the launch process (same-source start stamps), alongside the install folder and the RunningAppID claim. So playing holds through the launcher and the game it starts, and Stop is reachable throughout.
    - For a declared game, the needs-Steam notice waits for the follow. It is dropped when any successor shows inside the start window, and pushed once at the window end when none does. Undeclared games keep the notice at the exit, which is the WazHack path the 90.2-39 run passed.
    - Item 1 of the todo (launch and watch lines) and the Steam-relaunch half of item 2 were done by 90.2-34.
    - The options weighed and why argv, the parent chain and LaunchServices were rejected (one line each).
    - The known limits:
      - A Paradox Launcher already open before Play is not followed, and the game is found only if it starts from the install folder inside the window.
      - An argv[0] outside the root (for example, App Translocation) falls back to today's folder-only look.
      - Stop ends the follow and closes the game from the install folder but leaves the launcher open. The Stop kill set stays inside the install folder.
    - The live proof still owed: item 4 of `.planning/phases/90.2-steam-launch-mac-steam-adoption-and-the-router/90.2-GAP-HUMAN-UAT.md`, re-run on a signed build.
    - The related UX todo `2026-12-06-steam-direct-launch-early-exit-should-offer-to-start-steam-and-turn-off-the-setting.md` stays open and is untouched.
    - The commit hashes of Tasks 1 and 2.

    Then run `graphify update .` (its output is gitignored; nothing to commit).

    Commit as `docs(quick-261206-shw): close the launcher hand-off todo` with the two todo paths as the only pathspecs. The rename's source path is needed so the deletion is part of the commit.
  </action>
  <verify>
    <automated>test ! -e .planning/todos/pending/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md && test -f .planning/todos/completed/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md   # [HEAD=pending present, completed absent EXPECT exit 0]</automated>
    <automated>grep -c '^## Resolution' .planning/todos/completed/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md   # [HEAD=file absent EXPECT==1]</automated>
    <automated>base=$(git show 05f47e16f:.planning/todos/pending/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md) && diff <(sed -n 1,11p .planning/todos/completed/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md) <(printf '%s\n' "$base" | sed -n 1,11p)   # EXPECT no output, exit 0: frontmatter unchanged (the base read is captured first, so a failed `git show` fails the gate)</automated>
    <automated>names=$(git show --name-only --format= HEAD) && test -n "$names" && test "$(printf '%s\n' "$names" | grep -vc '^\.planning/todos/')" = 0   # EXPECT exit 0: the docs commit holds only todo paths (none of the other session's files); the git status is captured before the count so a failed `git show` cannot read as clean
    <automated>pnpm planning-gates 2>&1 | tail -15   # EXPECT every gate PASS. Formatter note: both todo paths are under `.planning`, which prettier ignores (`"ignored": true`, measured at plan time), so no prettier check is written</automated>
  </verify>
  <done>The todo sits in `completed/` with its frontmatter unchanged and a Resolution note that names the fix, its limits and the owed live re-run. The docs commit holds only the two todo paths, and planning-gates passes.</done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high. No threat here is high. Threat IDs use the quick's own namespace (`T-shw-NN`).

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| other processes on the Mac -> the follow's process listing | any process can sit under the Paradox root or name it in its args. The follow decides playing and the notice from that listing |
| a game's install folder -> the declared-launcher lookup | `launcher-settings.json` is game-shipped content that GameLib reads and parses |
| the follow -> Stop's kill set | what the follow sees must never widen what Stop signals |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-shw-01 | Spoofing | the follow's launcher-root match | low | mitigate | A candidate needs argv[0] (or its lsof-resolved executable) under `<root>/`, which the unchanged procscan rules check: args-only mentions, sibling folders and Steam helpers are out. It also needs a start stamp at least the leader's, from the same `probe::start_time` source. Tests (a) and (b) pin it. The effect of a false match is only a held `playing`; the follow signals nothing |
| T-shw-02 | Elevation of privilege | Stop during a launcher follow | medium | mitigate | `stop.rs` is not modified. Stop signals only stamped pids under the install folder. Test (c) asserts the launcher pid is never signalled |
| T-shw-03 | Information disclosure | the new INFO lines | low | mitigate | Lines give the launcher's table name, appIds and counts only. Test (e) asserts that no line holds the root path; no argv is logged |
| T-shw-04 | Denial of service | exit while a launcher follow runs | low | mitigate | The second `ps` is a bounded Helper spawn through procscan (the follow's `ps_timeout`), run only for a declared game when the claim and the folder show nothing. The follow keeps its Registrant and `CANCEL_SLICE` naps (D-19). An owed notice is dropped on cancel or shutdown, and nothing is added to the exit path |
| T-shw-05 | Tampering | a crafted `launcher-settings.json` | low | accept | The read is bounded to 64 KiB and parsed as JSON, and only the presence of two string keys is used. No path or value from the file reaches a scan, a spawn or a log. The worst outcome is following processes under the fixed Paradox root and deferring a notice |
| T-shw-SC | Tampering | package installs | low | accept | Nothing is installed: no manifest and no lockfile change |
</threat_model>

<verification>
- `launch_handoff`: 17 passed (12 existing and 5 new). `--lib` passes with the parser unit test. The `golden_direct_launch`, `golden_launch_watch`, `golden_stop` and `golden_launch` replays pass.
- The `direct_launch`, `launch_watch` and `stop` golden fixture directories are byte-identical to 05f47e16f. No `deltas.json` entry is added.
- `cargo clippy -p gamelib-steamlaunch --all-targets -- -D warnings` and `cargo fmt -p gamelib-steamlaunch --check` are clean. Any finding confined to `enrich.rs` belongs to the other session and is recorded, not fixed.
- The todo is moved and resolved, and `pnpm planning-gates` passes.
- Every commit was made with explicit pathspecs, and none touches `enrich.rs` or `tests/fixtures/golden/enrich/`.
</verification>

<success_criteria>
- Live-shaped Stellaris case, in the test world: playing holds from the click through the launcher and the game the launcher starts after the 90 s window shape, then one `done`. No needs-Steam notice.
- No unrelated process becomes a successor: an already-open launcher, an args-only mention, a sibling folder, or anything at all for an undeclared game.
- The WazHack path and every recorded golden are unchanged.
- The todo is closed, with the owed live re-run (90.2-GAP-HUMAN-UAT item 4) named.
</success_criteria>

<output>
Create `.planning/quick/261206-shw-launch-without-steam-follow-a-launcher-h/261206-shw-SUMMARY.md` when done. Include:
- the step-0 clippy output and the crate test totals before and after
- which Task 2 tests passed on first run
- the commit hashes
- a "Not verified live" line naming 90.2-GAP-HUMAN-UAT item 4
</output>
