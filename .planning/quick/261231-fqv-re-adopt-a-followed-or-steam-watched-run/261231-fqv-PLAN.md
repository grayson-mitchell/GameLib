---
phase: quick-261231-fqv
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/game/followed.rs
  - src-tauri/crates/gamelib-launch/src/game/owed.rs
  - src-tauri/crates/gamelib-launch/src/game/mod.rs
  - src-tauri/crates/gamelib-launch/tests/readopt.rs
  - src-tauri/crates/gamelib-steamlaunch/src/resume.rs
  - src-tauri/crates/gamelib-steamlaunch/src/lib.rs
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src-tauri/crates/gamelib-steamlaunch/src/steam_log.rs
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/ops.rs
  - src-tauri/crates/gamelib-steamlaunch/src/ctx.rs
  - src-tauri/crates/gamelib-steamlaunch/src/scripts.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_launch_watch.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs
autonomous: true
requirements: []

must_haves:
  truths:
    - "A game whose own launcher took it over (Stellaris, launch without Steam) shows Playing again after GameLib was force quit or closed and started again, and Play after the launcher and the game are closed"
    - "The same holds for a game started through Steam on macOS, also when only its launcher outside the install folder is open"
    - "The game counts as running again only when a recorded process still has its recorded start stamp; otherwise the record is removed, no status is sent and nothing is scanned"
    - "Stop on a resumed game ends the processes its own fresh scan finds under the install folder, as before the restart; no pid from a record is ever signalled"
    - "A resumed game brings no offer to play, no took-over notice and no launch-not-started notice, and does not run the after script itself"
    - "The page shows Playing whether it is ready before or after the resume, and a game ends with one done"
    - "A Play that registers its watch first keeps it: the resume then changes neither the status nor the record"
    - "GameLib's exit is not longer: a resumed follow ends with the shutdown token and leaves its record"
  artifacts:
    - path: "src-tauri/crates/gamelib-launch/src/game/followed.rs"
      provides: "the record: app id and stamped pids, in <appFolder>/launches/steam-<appId>-<hash>.followed"
      contains: "pub fn followed_games"
    - path: "src-tauri/crates/gamelib-steamlaunch/src/resume.rs"
      provides: "what a running watch keeps for the next start, and the boot step that follows a proven game again"
      contains: "pub fn resume_games"
    - path: "src-tauri/crates/gamelib-steamlaunch/src/watch.rs"
      provides: "FollowKind::Resumed, and the registry as the one owner of the record's write and removal"
      contains: "Resumed"
  key_links:
    - from: "src-tauri/crates/gamelib-steamlaunch/src/watch.rs"
      to: "src-tauri/crates/gamelib-launch/src/game/followed.rs"
      via: "run_posix, run_win32 and follow hand the pids of each look to the registry, which writes; finish removes unless exit has begun"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/ops.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/resume.rs"
      via: "boot runs resume_games first, on the existing steamlaunch-boot thread"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/resume.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/watch.rs"
      via: "start_follow with FollowKind::Resumed, over insert_new"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/ctx.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/watch.rs"
      via: "production builds WatchRegistry::keeping(app folder); every other registry keeps nothing"
---

<objective>
Todo `2026-12-30-restart-forgets-a-game-that-was-handed-over`. The watch of a Steam launch and the follow of a launch without
Steam live in memory only, so a GameLib that crashed, was force quit or was closed while the game stayed open shows Play for
a running game. They leave a small record now, and the next start follows a game again when it can prove it.

Purpose: Playing and Stop for a game that is still running, and no second copy by accident.
Output: the record, the resumed follow, the boot step and their tests. No frontend, wire, notice, settings or shell crate
change: `ops::boot` keeps its signature, and its log lines reach `gamelib.log` through the `log` bridge as the watch's do.

## What was checked, and what it changes

1. **A launch without Steam leaves no launch record at all.** `readopt.rs` reads `.json` records; only `record_game_spawn`
   writes them, for runs with a funnel session, and `FunnelDirectGames::start` has none. So a game whose own first process
   still runs is lost too, not only one that was handed over. The todo assumed otherwise. The same record covers it (D-07).
2. **After scripts need nothing new.** `scripts.rs` keeps what is owed in `.owed` files, and `settle_left_over` runs each at
   the next start once `game_is_gone` says so (launch process, install folder, launcher root), once, under its own lock.
3. **Stop does not reach the launcher, today or after a resume.** `stop_steam_launched` scans the install folder only. That
   is a recorded limit with two tests (`stop_during_a_launcher_follow_ends_it_and_signals_only_the_install_folder`,
   `stop_with_only_the_launcher_open_signals_nothing_and_ends_playing`). A resumed game gets the same Stop, no more.
4. **GameLib records no play time for a Steam game.** `play_time.rs` reads Steam's own file after a `done` that follows a
   `playing`. A resumed follow sends both. For a dead game no frame is sent and no end time is made up.
5. **On Windows and Linux the RunningAppID poller already shows a game Steam runs after a restart.** Mac Steam writes no
   RunningAppID, so there the record is the only source.

## Decisions

- **D-01 The record** is `{version, appId, pids: [{pid, stamp}]}`. No path: the install folder comes from Steam's own files
  (`stop::resolve_install_folder`, what Stop uses) and the launcher from `direct::declared_launcher`, both read again at
  boot, so a forged record cannot name a folder. No start time: nothing would read it. The suffix `.followed` keeps it out
  of the `.json` scan of `readopt.rs` and the `.owed` scan.
- **D-02 Writing.** Written when a look sees the game up, with the pids that look found: under the folder, under the
  launcher root, and on macOS the live pids Steam's game log names for the app (stamped when the line is read). It is due
  again when a look names a pid the record lacks: at most every 5 s (`MEMBER_REFRESH_PERIOD`), but at once when the look
  names none of the recorded pids. A rewrite keeps the recorded pids that still answer their stamp. That matters: the follow
  scans the launcher root only when the folder is empty, so a record of the last look alone would lose an open launcher
  while the game runs. A process that ended is no reason to write, and an empty look never writes. No extra scan. A write
  that fails is one log line and never touches the watch.
- **D-03 Removing.** The end of the watch or follow removes it, whatever the end was, a Stop included. It stays when exit has
  begun, and when GameLib's quit cancelled the watch (`stop_for_quit`): the quit may leave the launcher open, and a game it
  did end fails the proof at the next start.
- **D-04 One owner per app.** `WatchRegistry` does every write and removal, under one lock, and only for the watch that is
  registered for the app. So two watches never fight over the file. It also remembers which apps it wrote a record for in
  this start, and the resume leaves those alone: a game launched by a link while GameLib starts is not a game to resume.
- **D-05 The resume.** A record counts when one of its pids answers its recorded stamp (`StampedKill::stamp_of`, which asks
  first whether the process is alive). Then a follow of kind `Resumed` starts: already seen, no hooks, no start window. It
  sends `playing` itself, holds the poller's claim so that one `done` goes out, and sees the game up while a proven pid
  lives, or the folder or the launcher root shows a process, or Steam's log, marked anew at the resume, has a run open.
- **D-06 Boot.** Inside the existing boot pass (`ops::boot`, thread `steamlaunch-boot`), before its adoption work: at most 64
  records, none begun after 2 s, no new thread but the follow's own, which holds the watch registrant.
- **D-07 A launch without Steam writes the record when it starts**, naming its process, so that a game that was never handed
  over is found too. Not for a Windows game under Proton on Linux: its processes run from Proton's folder, where neither
  the follow nor Stop looks. This is the one part the todo does not ask for by name; it stands alone in Task 2.

## Known limits, to repeat in the SUMMARY

- Stop with only the launcher open signals nothing and ends Playing, as before a restart.
- When every recorded process ended while GameLib was closed and the game runs on in a new one, it is not found.
- A Windows game under Proton started without Steam is not found.
</objective>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-12-30-restart-forgets-a-game-that-was-handed-over.md
@.claude/skills/gamelib-conventions/SKILL.md (only "The Rust shutdown contract" and "A formatter check belongs in every task's verify")

Read by range; `watch.rs` has 3098 lines and `tests/launch_handoff.rs` 2814. Under `src-tauri/crates/`:

- `gamelib-launch/src/game/owed.rs`, whole (139 lines): the pattern for `followed.rs`. `game/record.rs` 60-105
  (`MEMBER_REFRESH_PERIOD`, `RecordMember`) and 240-385 (`write_json`, `read_checked`, `remove_record`).
- `gamelib-steamlaunch/src/watch.rs`: 105-215 (`RunState`, `WatchHandle`), 220-345 (`WatchRegistry`, `cancel_watch`),
  460-485 (`announce_playing`), 734-935 (`FollowKind`, `Handoff`, `start_follow`), 1150-1370 (`run_posix`, `run_win32`),
  1370-1710 (`run_follow`, `follow`, `finish`), 2760-2900 (`production_wiring`: `assembled`).
- `gamelib-steamlaunch/src/steam_log.rs` 48-285. `src/stop.rs` 280-295 (`stop_for_quit`) and 160-200
  (`resolve_install_folder`). `src/direct.rs` 1428-1434 (`declared_launcher`) and 1625-1785 (`start_direct`).
- `gamelib-steamlaunch/src/ops.rs` 636-662, `src/ctx.rs` 140-175 (`Installed`, `bind_shutdown_only`) and 300-312.
- `gamelib-steamlaunch/tests/launch_handoff.rs`: 55-100, 138-300 (`World`: `script`, `script_steam_log`), 698-985 (`ctx`,
  `watch_host`, `quick`, `AfterScripts`, `Rig`), 1080-1125 and 1940-1990 (the launcher follow, Stop), 2610-2660 (the Steam
  route).

`stamp(pid)` depends on the pid only, so the same pid in a second `World` is the same process. The world's clock moves only
by the watch's own naps. `World::stamp_of` answers for a scripted pid for ever; a resumed follow needs it to stop at the
pid's `until_ms`, so change that in the world. `lines_for(app_id)` reads the captured log.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A followed launcher is Playing again after a restart, end to end</name>
  <files>src-tauri/crates/gamelib-launch/src/game/followed.rs, src-tauri/crates/gamelib-launch/src/game/owed.rs, src-tauri/crates/gamelib-launch/src/game/mod.rs, src-tauri/crates/gamelib-launch/tests/readopt.rs, src-tauri/crates/gamelib-steamlaunch/src/resume.rs, src-tauri/crates/gamelib-steamlaunch/src/lib.rs, src-tauri/crates/gamelib-steamlaunch/src/watch.rs, src-tauri/crates/gamelib-steamlaunch/src/ops.rs, src-tauri/crates/gamelib-steamlaunch/src/ctx.rs, src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs</files>
  <behavior>
    `followed.rs`, unit tests:
    - What was written is read back until it is removed; removing twice is fine.
    - A file that is no record or is filed under another appId is removed; one of a newer version stays; on unix a symlink is left alone with its target untouched, and a file readable by others is removed.
    `gamelib-launch/tests/readopt.rs`: a `.followed` file beside the launch records survives `start`, whose report stays all zero; `owed_scripts` leaves it too, and `followed_games` leaves a `.json` and an `.owed` file.
    `launch_handoff.rs`, two rigs over one temp app folder, the second rig being the next start:
    - Stellaris: launcher declared, leader gone after 500 ms, launcher (pid 5000) seen by the follow. The record names 5000. The shutdown token fires: the follow ends, no `done`, the record is still there. Second rig: launcher until 60 000, game (pid 5088) under the folder from 20 000 to 50 000. `resume_games` answers one resumed. Frames are playing, done and nothing else; the end is after 60 000; no notice, no miss, no signal, no after script asked for; the record is gone.
    - `announce_playing` right after the resume sends `playing` for it, so a page that loads later learns it.
    - No recorded pid alive: one removed, no frame, no `ps` run, no watch registered, the record gone.
    - A recorded pid alive with another stamp (a reused pid): the same answer.
    `watch.rs`, module `production_wiring`: `ops::boot` over the `assembled` hosts (an `Installed` bound with `bind_shutdown_only`, a keeping registry, a record whose pid is proven) leaves a watch registered for the app.
    `resume.rs`, unit tests of when a record is due and what it then holds: a new pid within 5 s waits; a look with no recorded pid does not; a look with recorded pids only, or with none at all, never is; a rewrite keeps a recorded pid that still answers its stamp and drops one that does not.
  </behavior>
  <action>
    Write the tests first and see them fail on their assertions.

    **Record (D-01).** `followed.rs` in `gamelib_launch::game`: `FOLLOWED_VERSION` 1, `FOLLOWED_CAP` 64 files per boot, `FOLLOWED_PIDS` 64 pids per record, `FollowedGame { version, app_id, pids: Vec<RecordMember> }` (camelCase, unknown fields denied), `write_followed`, `remove_followed`, `followed_games`. The path is `owed_path`'s with the suffix `.followed`. Do not copy the reading rules: turn `read_owed` and the loop of `owed_scripts` into `pub(super)` helpers that take the suffix, the version, the cap and the path function, and let both files call them. The answers of `owed.rs` and its tests stay as they are.

    **Registry (D-04).** `WatchRegistry::new()` keeps nothing, so every existing test and golden replay writes no file. `WatchRegistry::keeping(app_folder)` is the production one; `ctx.rs` builds it over `paths.app_folder`. Two methods, with an owner of type `Option<&Arc<WatchHandle>>` (`None` is a launch with no watch yet): `keep` writes only when the app's registered watch is the owner; `forget` removes unless another watch is registered. Both take a lock of their own first and look at the map of watches under it; nothing takes that lock while it holds the map's.

    **Keeping (D-02, D-03).** In `resume.rs` a small `Kept`, one per watch thread: what was last written and when, with the rule of D-02 as a pure function. A resumed follow's starts from the proven pids. `follow` keeps the list of the pids it found instead of their count, and hands it to `Kept` on each look that is up. `finish` calls `forget` before `remove_if`, unless the ctx is shutting down.

    **Resume (D-05).** `FollowKind::Resumed`, and `Handoff` gains the proven pids (`known`, empty by default). For this kind `follow` starts as seen, looks at once, and counts a look as up when a known pid still answers its stamp, also when a scan failed. Its log lines are its own and name no folder (the existing ones say `under {folder}`). `run_follow` sends `playing` through the same locked transition as every frame, never after a cancel, and takes the poller's claim on every platform, handing its ticket to `finish` as `run` does. The early and late kinds keep their behaviour to the letter.
    `resume_games(ctx, host, opts)` reads the records, checks each appId with `ops::valid_app_id`, proves the pids, resolves the folder and calls `start_follow` with the declared launcher and, as `after_stamp`, the lowest recorded stamp. Nothing proven or a bad appId: `forget`. A record this start wrote (D-04), no folder although a pid is proven, a watch already running, a thread that did not start, the 2 s bound or a shutdown: left as it is. It answers three counts (resumed, removed, left) and logs them in one line when any is not zero.

    **Boot (D-06).** `ops::boot` calls it first, with the watch host and the options of `hosts.direct.follow`. Its answer stays the count of adoptions, and nothing in `src-tauri/src` is edited.

    New log lines carry the appId and fixed words or counts: no pid, no path, no text of a record (`RecordError::word` for a failure).
  </action>
  <verify>
    <automated>set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-fqv-target"; cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib --test readopt 2>&1 | grep -E '^test result|^error|FAILED|panicked' | tail -40 && cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch --lib --test launch_handoff --test golden_launch_watch --test golden_direct_launch --test golden_stop 2>&1 | grep -E '^test result|^error|FAILED|panicked' | tail -40</automated>
  </verify>
  <done>A followed launcher is Playing again in a second start over the same app folder and ends with one done; a record without a proven pid only disappears; the production boot pass runs the resume; no golden fixture changed</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The other ways in and out: Steam launches, a plain launch without Steam, Stop, quit, Play</name>
  <files>src-tauri/crates/gamelib-steamlaunch/src/steam_log.rs, src-tauri/crates/gamelib-steamlaunch/src/watch.rs, src-tauri/crates/gamelib-steamlaunch/src/resume.rs, src-tauri/crates/gamelib-steamlaunch/src/direct.rs, src-tauri/crates/gamelib-steamlaunch/src/stop.rs, src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs, src-tauri/crates/gamelib-steamlaunch/tests/golden_launch_watch.rs, src-tauri/crates/gamelib-steamlaunch/tests/direct_hosts.rs</files>
  <behavior>
    Steam launch on macOS (`launch_handoff.rs`):
    - A game under the folder: the record names its pid once Playing; after the restart playing, done, with no launching and no miss.
    - Only Steam's log shows it (launch line, then an attach line for pid 82, whose program is outside the folder, and no launcher declared): the record names 82. After the restart Playing holds while 82 lives and no scan finds anything. A new attach line for pid 83 before 82 ends keeps it Playing until `Remove`; then one done.
    - An attach line for a pid that is not alive when it is read is never recorded, also when that number is alive later.
    - A second restart works from the record the resumed follow kept.
    Windows and Linux (`golden_launch_watch.rs`, existing cases replayed with a keeping registry; frames and results as recorded):
    - `win32-normal-launching-playing-done` and `win32-successor-found-by-confirm-scan`: the record names the tracked pids, then the successor's, and is gone after done.
    - `posix-poller-hand-back`: no record is left once the poller has the game.
    Launch without Steam (D-07 and the follow):
    - Launcher 5000 open while game 5088 runs, and GameLib closes then: the record names both, and after the restart Playing holds until the launcher ends too, not only the game.
    - GameLib closes while the launched process runs: the record names it; after the restart playing, done.
    - The record is gone after a process GameLib killed, after a follow that found no successor, and when no follow could start.
    - `direct_hosts.rs`: a native Linux game leaves a record, a Windows game under Proton none.
    Stop, quit, Play (`launch_handoff.rs`):
    - Stop on a resumed game with launcher 5000 and game 5088: only 5088 is signalled, one done, the record gone. With only the launcher open: outcome `no-process`, nothing signalled, one done.
    - `stop_for_quit` with only the launcher open leaves the record, and the next start is Playing. A normal Stop removes it.
    - A watch registered before the resume: `resume_games` answers one left, sends nothing and leaves the file as it was. The same for a launch without Steam that this start began, which has a record and no watch yet.
    - A Play after the resume joins the resumed follow (`AlreadyWatching`): no launching, no second thread, one done.
    Unit tests: `keep` for a handle that is not registered writes nothing, and `forget` leaves the file while another watch is registered.
  </behavior>
  <action>
    **Steam's log.** `LogEvent::Launched` also carries the pid when it fits `u32`. `SteamLaunchLog` collects the pids of both tracked-process shapes for its app and hands each out once (`take_new_pids`, at most 64 waiting; a new Steam session or a replaced log drops them). `SteamLaunchState`, `run_open` and `may_hand_over` answer as before, and no line of the log is logged. `run_posix` and `follow` take them right after each `poll`, whether or not the look is up, and `Kept` stamps each at once and only then: a pid without a stamp is dropped for good, one whose stamp changed later is dropped too. That is what keeps a reused number out of the record.

    **Watches.** `run_posix` hands `Kept` the folder's pids on each look that is up, by the folder or by the log. `run_win32` hands it the tracked pids when it starts tracking and when it finds a successor. For the resumed kind `follow` reads `run_open()` where the live kinds read the launch claim, with the same `mac_steam_running` guard.

    **Launch without Steam (D-07).** In `start_direct`, after a successful start and before the gate opens, call `keep` with no owner, for a start stamp that is known and any kind but `Proton`. In the exit callback call `forget` with no owner wherever no follow takes over: no follow host, killed by GameLib, or a follow that did not start. A follow that started removes it itself.

    **Quit.** `stop_for_quit` cancels through a variant of `cancel_watch` that marks the handle, and `finish` then leaves the record. Everything else in `stop.rs` stays.
  </action>
  <verify>
    <automated>set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-fqv-target"; cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-steamlaunch 2>&1 | grep -E '^test result|^error|FAILED|panicked' | tail -40</automated>
  </verify>
  <done>Every route that shows Playing leaves a record while the game runs and none after it, Stop reaches exactly what it reached before a restart, and the whole crate passes with its fixtures unchanged</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: What a record must never do, true docs, and the full checks</name>
  <files>src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs, src-tauri/crates/gamelib-steamlaunch/src/watch.rs, src-tauri/crates/gamelib-steamlaunch/src/steam_log.rs, src-tauri/crates/gamelib-steamlaunch/src/scripts.rs, src-tauri/crates/gamelib-steamlaunch/src/resume.rs, src-tauri/crates/gamelib-launch/src/game/mod.rs, src-tauri/crates/gamelib-launch/src/game/followed.rs</files>
  <behavior>
    - A forged record that names a live process that is not the game (the world's Steam, pid 50, with its true stamp): the game shows Playing at most; Stop signals nothing and ends it with one done, and pid 50 still runs.
    - A record whose appId is not a number is removed and starts nothing.
    - A proven pid but no install folder (no library holds the app): one left, no frame, the record kept.
    - The app folder's `launches` is a symlink: a launch runs as always, nothing is written through the link, and one warning names the appId and a fixed word.
    - The shutdown token fires during a resumed follow: its registrant is released, no done goes out and the record stays.
    - Every line `lines_for` finds for a game that was only resumed, never launched, in this test contains no pid and no path.
  </behavior>
  <action>
    Add the tests above to `launch_handoff.rs` (one per line, in its section for the restart). Where one passes at once because Task 1 already did it right, say so in the SUMMARY; do not weaken the code to see it fail.

    Module docs, in the present tense and only where they became untrue or are missing: `watch.rs` (the record, the resumed follow, that a quit and an exit keep the record, the known limits of Stop and of the resume, and the paragraph on exit), `steam_log.rs` (it hands out the pids of tracked processes, for the record only), `scripts.rs` (a resumed follow never settles an after script: `settle_left_over` does), `resume.rs` and `followed.rs` (a record is only a claim: nothing signals on its word), and the bullet list of `game/mod.rs`.
  </action>
  <verify>
    <automated>set -o pipefail; export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/gamelib-fqv-target"; cargo test --locked --manifest-path src-tauri/Cargo.toml -p gamelib-launch -p gamelib-steamlaunch 2>&1 | grep -E '^test result|^error|FAILED|panicked' | tail -80 && cargo +1.99.1 clippy --locked --manifest-path src-tauri/Cargo.toml -p gamelib-launch -p gamelib-steamlaunch --all-targets -- -D warnings 2>&1 | grep -E '^(warning|error)|Finished' | tail -40 && cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch -p gamelib-steamlaunch -- --check && npx jest --selectProjects Meta --runTestsByPath meta/__tests__/rustSourceRules.test.ts 2>&1 | tail -30</automated>
  </verify>
  <done>No record can signal, scan a folder of its choosing or stop the exit; both crates, clippy, fmt and the Rust source gate pass</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| `<appFolder>/launches/*.followed` -> boot | a file any process of the same user can write, read before the user does anything |
| the process table -> proof | pids are reused, so a pid alone names nobody |
| Steam's `gameprocess_log.txt` -> record | another program's file, with folders, launch options and pids of ended processes |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-fqv-01 | Elevation of privilege | a forged record that gets another process signalled | high | mitigate | no code path signals a recorded pid; Stop signals only what its own stamped scan of the install folder finds; Task 3 forges a record for a live process |
| T-fqv-02 | Spoofing | pid reuse between the write and the boot | medium | mitigate | `stamp_of` must equal the recorded stamp; pids from Steam's log are stamped when the line is read, once; tests in Tasks 1 and 2 |
| T-fqv-03 | Tampering | a symlink or a foreign file at the record or the folder | medium | mitigate | the checked read and atomic write of `record.rs`: regular file, no link followed, own user, mode 0600, 64 KiB; only a regular file of the user's own is ever removed |
| T-fqv-04 | Tampering | a record that points a scan at a folder of its choosing | medium | mitigate | the record holds no path; folder and launcher root are read from Steam's files and the game's own marker (D-01) |
| T-fqv-05 | Spoofing | a forged record shows a game as Playing | low | accept | the writer already runs as the user; the state is display only and Stop ends it |
| T-fqv-06 | Information disclosure | pids or private paths in `gamelib.log` | medium | mitigate | a resumed follow has log lines of its own with the appId, counts and fixed words only; Task 3 checks them |
| T-fqv-07 | Denial of service | many or damaged records at boot, or a write that blocks a watch | medium | mitigate | 64 records, 64 pids each, 2 s, off the setup thread; no scan before a proof; one write per 5 s at most, on the watch's own thread |
| T-fqv-08 | Denial of service | a resumed follow that holds the exit | medium | mitigate | the existing watch thread and registrant, naps in slices, ends with the token; Task 3 tests it |
| T-fqv-09 | Tampering | an old watch that removes a newer one's record | low | mitigate | the registry owns the file and checks the registered handle under one lock (D-04) |
| T-fqv-SC | Tampering | package installs | high | mitigate | none: no dependency is added and every cargo call runs with `--locked` |
</threat_model>

<verification>
- Run from the checkout root. Use the private target folder: the shared one is huge and can run stale binaries. Its first
  build takes minutes, so give cargo a 600000 ms timeout. Delete the folder at the end.
- The jest gate in Task 3 needs `node_modules`: in a fresh worktree run `pnpm install --frozen-lockfile` first. No other
  build prep is needed, because the shell crate is not built. CI's whole-workspace run compiles it on all three systems.
- Prettier has no parser for Rust (`npx prettier --file-info` answers `"inferredParser": null`) and ignores `.planning`, so
  there is no prettier check here; `cargo fmt` is the formatter check.
- `git diff --quiet "$(git merge-base HEAD main)" -- src-tauri/src src-tauri/crates/gamelib-steamlaunch/tests/fixtures src-tauri/Cargo.lock` exits 0.
- Shutdown contract: no new process, no new timer and no new thread but the follow's own, which registers as every watch
  does. The boot step has a bound and runs inside the tracked boot pass.
- Do not edit ROADMAP.md, STATE.md or the todo. The todo stays pending until the live check passes.
- After the merge the orchestrator runs `graphify update .`.

**Remaining human check, not a task** (todo: `ready: live-gate`). macOS, a restarted `pnpm tauri:dev`:

1. Stellaris with "Launch without Steam" on, launcher left open. Force quit GameLib and start it again: Playing. Close the
   launcher: Play.
2. A Mac game started through Steam: force quit GameLib and start it again: Playing. Stop ends the game.
3. The same with Stellaris through Steam and only its launcher open: Playing, then Play once it is closed.
4. An ordinary game with "Launch without Steam" on (D-07): Playing after the restart, and Play when it is quit.
5. Close a game while GameLib is closed, then start GameLib: Play, with no flicker of Playing.

`gamelib.log` says after the start how many games were followed again.
</verification>

<success_criteria>
- Every `must_haves` truth is held by a named test, bar the live check above.
- Both crates' suites, clippy with no warning, fmt and the Rust source gate pass; no recorded fixture and nothing under
  `src-tauri/src` changed.
</success_criteria>

<output>
Create `.planning/quick/261231-fqv-re-adopt-a-followed-or-steam-watched-run/261231-fqv-SUMMARY.md` when done, with the known
limits above, the todo's wrong assumption (point 1 of the objective) and the live check that is still owed.
</output>
