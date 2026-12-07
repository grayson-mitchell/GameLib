---
phase: quick-261128-vqs
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/game/record.rs
  - src-tauri/crates/gamelib-launch/src/game/capture.rs
  - src-tauri/crates/gamelib-launch/src/game/readopt.rs
  - src-tauri/crates/gamelib-launch/tests/readopt.rs
  - src-tauri/crates/gamelib-launch/src/funnel/session.rs
  - src-tauri/crates/gamelib-launch/src/funnel/log.rs
  - src-tauri/crates/gamelib-launch/src/runner/stream.rs
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-launch/src/runner/wine_command.rs
  - src-tauri/crates/gamelib-launch/tests/stub_game.rs
  - .planning/todos/pending/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md
  - .planning/todos/completed/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md
autonomous: true
requirements:
  - "quick:261128-vqs"
  - "todo:2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file"

estimate:
  tokens: 155000
  raw_tokens: 155000
  tasks: 3
  confidence: low
  # estimate-calibration 2026-11-28: factor 1, 0 samples, confidence low. basis: fixed 30k (workflow, summary
  # template, this plan, the conventions skill, the todo, the t6t SUMMARY) + T1 50k (record.rs 490 and capture.rs
  # 417 and readopt.rs 523 whole, tests/readopt.rs slices, readopt + unit runs) + T2 50k (session.rs 329, log.rs
  # 1-140, stream.rs 77-105, call_runner.rs 550-660, wine_command.rs 440-530, stub_game.rs slices, unit, stub_game
  # and golden runs, two clippy runs) + T3 25k (the watch again, two tests, the whole crate, two clippy runs, the todo)

must_haves:
  truths:
    - "A re-adopted game whose record carries a capture offset, and whose capture file passes its writer's checks, has its output from that offset on appended to its per-game log through the same append-only funnel::log writer as the re-adopted line, and that log gains RE_ADOPTED_RESUMED_LINE in place of RE_ADOPTED_LINE"
    - "The resumed tail reads the capture file to its end after the game is proved over and before the exit watch removes the file (drain, then removal, the live arms' order); a tail cut short by the shutdown token leaves the file and the record in place"
    - "A capture file that fails a check (a symlink or other non-regular file, another owner, a mode other than 0600, shorter than the recorded offset, or two candidate files for one sideload launch) and a record with no offset both get the unchanged D-09 behaviour: RE_ADOPTED_LINE and nothing tailed; nothing read through a swapped file reaches any log"
    - "A live game run whose output goes to its game's launch log (an enabled target, no sanitizer) writes captureOffset 0 at spawn, then the offset its tail handed on: the first advance at once, after that at most once per CAPTURE_OFFSET_PERIOD (5 s), and once more when the shutdown token drops the run; a run whose game log is off writes no offset"
    - "A resumed tail keeps its record's offset current the same way, and one stopped by the shutdown token leaves in the record the offset it reached"
    - "RECORD_VERSION is 2; a version-1 record still reads (as version 2 with no offset, so it gets the D-09 fallback), and a build that reads only version 1 leaves a version-2 record in place as a newer build's instead of deleting it as undecodable"
    - "Every rewrite of a session's kept record (member refresh, quit-kill mark, capture offset) takes its snapshot and writes it under one lock, so a stale snapshot never lands over a newer one"
    - "No line written to gamelib.log carries a path, a pid, an app name or captured text; the one new line is fixed words plus a refusal word"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/game/capture.rs
      provides: "ResumeRefusal, open_resumable, resumable_capture, tail_file with offset reports, tail passing them through"
      contains: "pub fn resumable_capture"
    - path: src-tauri/crates/gamelib-launch/src/game/record.rs
      provides: "capture_offset on LaunchRecord, RECORD_VERSION 2 reading 1, CAPTURE_OFFSET_PERIOD, CaptureOffsetKeeper, the game-log predicate on record_game_spawn"
      contains: "pub capture_offset: Option<u64>,"
    - path: src-tauri/crates/gamelib-launch/src/game/readopt.rs
      provides: "the resumed tail joined with the exit watch, RE_ADOPTED_RESUMED_LINE, the refusal line, the D-09 fallback"
      contains: "RE_ADOPTED_RESUMED_LINE"
    - path: src-tauri/crates/gamelib-launch/src/funnel/session.rs
      provides: "replace_capture_offset and lock_record_writes"
      contains: "pub fn replace_capture_offset"
    - path: .planning/todos/completed/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (2026-11-28, quick 261128-vqs)"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/game/readopt.rs
      to: src-tauri/crates/gamelib-launch/src/game/capture.rs
      via: "adopt calls resumable_capture on the record's offset; watch runs tail_file joined with wait_for_end"
      pattern: "resumable_capture"
    - from: src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
      to: src-tauri/crates/gamelib-launch/src/game/record.rs
      via: "execute_game hands its tail's offsets to a CaptureOffsetKeeper and flushes it on Ended::Shutdown"
      pattern: "CaptureOffsetKeeper"
    - from: src-tauri/crates/gamelib-launch/src/runner/wine_command.rs
      to: src-tauri/crates/gamelib-launch/src/game/record.rs
      via: "run_game hands its tail's offsets to a CaptureOffsetKeeper and flushes it on Ended::Shutdown"
      pattern: "CaptureOffsetKeeper"
    - from: src-tauri/crates/gamelib-launch/src/game/record.rs
      to: src-tauri/crates/gamelib-launch/src/funnel/session.rs
      via: "the keeper's write takes lock_record_writes, then replace_capture_offset, then write_atomic"
      pattern: "replace_capture_offset"
    - from: src-tauri/crates/gamelib-launch/src/game/record.rs
      to: src-tauri/crates/gamelib-launch/src/funnel/log.rs
      via: "record_game_spawn asks whether the run writes to launch_log_target(app, runner), the target LaunchLog::open resolves"
      pattern: "launch_log_target"
---

<objective>
Close todo `2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file` (Phase 88.3 plan 88.3-09,
D-09 and D-29 of 88-CONTEXT.md). When GameLib crashes or is Force Quit while a game runs, the next start re-adopts
the game but stops logging its output (D-09). The game keeps writing to its private capture file under
`<appFolder>/launches/`, so the player's per-game log has a hole from the re-adoption on.

Purpose: a re-adopted game's per-game log carries on from where the crashed GameLib stopped. The capture file is
only ever read through its writer's checks, and nothing about the change reaches `gamelib.log` beyond fixed words.

Output: a `captureOffset` in the launch record, kept current by the live tailer at a bounded cadence; a re-adopted
game's exit watch that resumes the tail at that offset and drains it before the file's removal; the D-09 line kept
as the fallback when a check fails; cargo tests for each; the todo closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.planning/todos/pending/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md
@.planning/quick/261128-t6t-game-output-capture-files-under-launches/261128-t6t-SUMMARY.md

Load `Skill("gamelib-conventions")` before writing code. The Rust shutdown contract applies. This plan adds no
spawn, no task, no timer and no registrant. The resumed tail runs inside the exit watch's own future, so it is
covered by the `readopt-watch` registrant the watch already holds from adoption to its end. The offset reports run
on the tail's own loop (after a read and on its existing 100 ms idle poll). Boot gains at most two
`symlink_metadata` calls and one open per adopted game, inside the boot scan's existing bound.

**What is there at HEAD (f8d0e81d5, checked at planning):**
- `capture::tail(path, offset, on_chunk, done)` already starts at an offset. It opens by path through
  `tokio::fs::File::open`, which follows a symlink. Its returned position counts bytes still held in `pending` (a
  UTF-8 character split across two reads). Both arms call it with offset 0: `call_runner.rs:610` and
  `wine_command.rs:493`.
- The record's kept snapshot lives in the session (`SessionState.record`, `funnel/session.rs`). Two functions
  rewrite it: `record::refresh_members`, called only after the leader has gone with the group alive
  (`end::wait_end_observed`'s `on_group_alive`, so never while the leader lives), and `record::mark_quit_killed`
  (from `funnel/run.rs:839` and `readopt.rs:503`). Each takes its snapshot under the sessions lock and writes it
  after releasing that lock, so two writers can land out of order.
- `read_record` accepts exactly `RECORD_VERSION` (1). It refuses another version as `Version`, which the boot scan
  leaves in place ("a newer build's record ... not ours to judge or to delete"). It refuses an unknown field as
  `Decode`, which the boot scan deletes as junk when the file is ours.
- A live game run writes its output to its call's log targets only when that target is enabled
  (`LogTargets::resolve` drops a disabled hand-off), through the call's `log_sanitizer` if it has one
  (`call_runner.rs:394-421`). The funnel's game-log hand-off is disabled when the game's `verboseLogs` is off
  (`funnel/run.rs:411`). A call's targets can also include the runner's own log, so a non-empty target list does
  not mean the game's log was written.
- The per-game log writer (`gamelib_log`) is a thread fed by a bounded channel. A SIGKILL loses what is still in
  the channel, so an offset recorded as delivered can be a little ahead of what reached the disk. This plan does
  not change that.

**Design decisions (planner's; there is no CONTEXT.md for a quick task):**
- DD-1 The field. `LaunchRecord.capture_offset: Option<u64>` (`captureOffset`, `#[serde(default)]`, serialized as
  `null` when none, like `killedAtMs`). It is the byte offset of the launch's capture file that its tail had handed
  to the game's launch log when the record was last written. It is always at a character boundary (bytes held in
  `pending` are not counted). `None` means the launch's output did not go to that log, or the record is version 1,
  and either way re-adoption takes the D-09 fallback. `None` is not the same as 0. A version-1 record, which never
  measured an offset, must not resume from 0 and repeat everything the crashed GameLib had already logged.
- DD-2 Version bump. `RECORD_VERSION` becomes 2, and the reader accepts 1 and 2 (`OLDEST_RECORD_VERSION = 1`). The
  version gate is how a build tells a newer build's record (left in place) from junk (deleted). Without the bump, a
  build from before this change (a dev build; neither `record.rs` nor `capture.rs` exists at tag v0.10, so no
  shipped build reads records) would read `captureOffset` as an unknown field and delete a live game's record. The
  new reader accepts version 1, so a game running across the upgrade is still re-adopted. A version-1 record is
  normalized on read to `version: RECORD_VERSION, capture_offset: None`, so any later rewrite of it is a clean v2.
- DD-3 Which file. The record names no arm. Re-adoption finds the file through `capture::capture_files_of_launch`
  (t6t DD-5): one candidate for a store runner, and two for a `sideload` (its runner arm and its Wine arm). Exactly
  one candidate may exist (`symlink_metadata` succeeds, whatever its type). None existing is `missing`. Two existing
  is `ambiguous`. Either one refuses, never guesses. A stale file from the sideload's other arm only survives a
  failed removal or a record-less crash, so this rarely refuses a real resume. When it does, the result is the safe
  D-09 behaviour.
- DD-4 The checks ("its writer's checks"). `open_resumable(path, offset)` mirrors `read_record`, platform for
  platform. First a `symlink_metadata` regular-file check. Then a read-only open with `O_NOFOLLOW` on unix. Then on
  the opened handle's own metadata: a regular file, on unix owned by `geteuid()` with `mode & 0o777 == 0o600`
  (exactly what `create_capture` sets), and a length of at least the offset. The handle that passed is the one
  tailed (`tail_file` takes the opened file), so swapping the file after the check does not change what is read.
  Refusal words: `missing`, `ambiguous`, `not-regular`, `insecure`, `short`, `io`.
- DD-5 Which runs record an offset. `record_game_spawn` gains a predicate `logs_to: &dyn Fn(&LogTarget) -> bool`.
  The record gets `Some(0)` only when the run writes, unsanitized, to the game's own launch-log target. That target
  is `funnel::log::launch_log_target(app_name, runner)`, the one `LaunchLog::open` (and so `open_appending`)
  resolves. Otherwise it gets `None`. So a resumed tail writes only where the live run did, never into a log the
  player turned off. The runner arm passes `self.log_sanitizer.is_none() && targets.writes_to(t)`. The Wine arm
  passes `targets.writes_to(t)`, because it has no sanitizer.
- DD-6 Report cadence. `capture::tail_file` calls `on_offset(delivered)` after every read that handed text on, on
  every idle poll it already makes (`TAIL_POLL`, 100 ms), and once at its end. `record::CaptureOffsetKeeper`
  decides when to write. It writes nothing when the offset has not grown past the one last written. It writes the
  first advance at once. After that it writes at most once per `CAPTURE_OFFSET_PERIOD` (5 s). A report that is not
  yet due is noted. `flush` writes the noted offset now, and is used where a tail ends with the game still running
  (`Ended::Shutdown` in both arms, the resumed tail's shutdown and cut-short returns). So a chatty game costs about
  one record rewrite every 5 s, and a silent one costs none. After a crash the resumed log can repeat at most about
  5 s of output (never after a graceful quit that left the game running, thanks to the flush). After a write fails,
  the keeper writes nothing more for that run, so an unwritable folder costs one `Launch record not updated (<word>)`
  line per run and not one every 5 s. `Instant` (monotonic) is the clock, not the context's wall clock. The keeper
  only acts for a session whose kept record tracks an offset: `replace_capture_offset` answers `None` for no record,
  a quit-killed session, a record with `capture_offset: None`, or an offset that is not larger.
- DD-7 One write lock. The offset keeper rewrites the record far more often than `refresh_members` did. Without a
  lock, a keeper snapshot taken just before the quit's kill could land after the `quitKilled` rewrite, and the next
  start would lose the owed after-script (D-31). `LaunchSessions` gains `record_writes: Mutex<()>` and
  `lock_record_writes()`. `refresh_members`, `mark_quit_killed` and the keeper's write each hold it across
  `replace_*`/`quit_killed_record` and `write_atomic`. The lock order is always the write lock, then the sessions
  lock. No holder takes a game handle lock, so the quit hook (which runs under a handle lock) cannot deadlock.
- DD-8 The watch. `adopt` decides the resume before it writes its line. For an offset, it calls
  `resumable_capture`. On `Ok(file)` it writes `RE_ADOPTED_RESUMED_LINE`. On `Err(why)` it writes one `gamelib.log`
  warning, `Game output of a re-adopted launch not resumed (<why>)`, plus the unchanged `RE_ADOPTED_LINE`. With no
  offset it writes `RE_ADOPTED_LINE` and no warning (the player's log was off, or the record is v1). The watch joins
  two futures. One is the tail (`tail_file` raced against the shutdown token, `biased` toward the token, answering
  whether it drained). The other is `wait_for_end` followed by `done.send(true)`. The watch goes on to
  `finish_session` and `discard_launch_captures` only when the game is over AND the tail drained, so the file is
  removed only after the tail reached its end. On the token, the tail stops at once and does not drain: a catch-up
  over a large backlog must not hold the exit, and the next start resumes from the recorded offset. The watch then
  returns, with the record and the file kept.
- DD-9 Line text. `RE_ADOPTED_LINE` keeps its exact text as the D-09 fallback. The new constant is
  `RE_ADOPTED_RESUMED_LINE` = "GameLib restarted while this game was running and has re-adopted it. Capture of this
  session's output resumed; the last few seconds before the restart may appear twice." It carries no path, pid or
  name. The resumed output goes through `LaunchLog::write_raw` on the `open_appending` writer, which has no rotation.
- Out of scope, not entangled: `2026-11-28-launches-folder-is-created-0755-by-the-capture-file.md` (this plan does
  not touch `create_capture`'s folder creation). The live arms keep draining on `Ended::Shutdown` as they do today.
  A large catch-up backlog can fill the log writer's bounded channel, whose drops the writer already counts and
  reports (T-261128-vqs-06).

**Read once, in these ranges:** `src-tauri/crates/gamelib-launch/src/game/capture.rs` (whole, 417 lines);
`src-tauri/crates/gamelib-launch/src/game/record.rs` (whole, 490); `src-tauri/crates/gamelib-launch/src/game/readopt.rs`
(whole, 523); `src-tauri/crates/gamelib-launch/src/funnel/session.rs` (whole, 329);
`src-tauri/crates/gamelib-launch/src/funnel/log.rs` 85-140; `src-tauri/crates/gamelib-launch/src/runner/stream.rs` 75-105;
`src-tauri/crates/gamelib-launch/src/runner/call_runner.rs` 380-450 and 550-660;
`src-tauri/crates/gamelib-launch/src/runner/wine_command.rs` 185-235 and 440-530;
`src-tauri/crates/gamelib-launch/tests/readopt.rs` 1-60, 165-290, 540-590, 645-736, 930-1000;
`src-tauri/crates/gamelib-launch/tests/stub_game.rs` 115-150, 830-870, 919-1000, 1101-1150, 1510-1615.
</context>

<tasks>

<task type="tracer">
  <name>Task 1 (tracer): a re-adopted game's log resumes from its record's offset, through the capture file's checks, end to end on a real adopted game</name>
  <files>src-tauri/crates/gamelib-launch/src/game/record.rs, src-tauri/crates/gamelib-launch/src/game/capture.rs, src-tauri/crates/gamelib-launch/src/game/readopt.rs, src-tauri/crates/gamelib-launch/tests/readopt.rs</files>
  <precondition>`git status --porcelain -- src-tauri/crates/gamelib-launch` prints nothing (Phase 88.3 is executing and other quick tasks have worked in this crate in the same working tree; if anything there is uncommitted, wait for its commit rather than build or commit over it)</precondition>
  <read_first>record.rs (whole); capture.rs (whole); readopt.rs (whole); tests/readopt.rs 1-60, 165-290 (sample, plant, the reader tests), 540-590 (Lines), 645-736 (running_record, write_record, plant_captures, spawn_idle_game, lines_with), 930-1000 (the stop test, the keep-capture test)</read_first>
  <behavior>
    - Tracer (tests/readopt.rs a_re_adopted_game_resumes_its_capture_from_the_recorded_offset): the sideload capture of "stubapp" holds "before\n"; the record says captureOffset 7; after `start`, adopted == 1 and the game's log holds RE_ADOPTED_RESUMED_LINE once and RE_ADOPTED_LINE never; "after one\n" appended to the file reaches the game's log; "last words\n" appended right before a Stop (kill_tracked) is in the game's log by the time the capture file is gone and the session has finished; "before" never reaches the game's log; END_OF_LOG is the game log's last raw entry and comes after "last words"
    - a_swapped_capture_is_not_resumed (unix): the sideload capture path is a symlink to a victim file holding "secret\n", record offset 0: adopted == 1, the game's log holds RE_ADOPTED_LINE and no "secret", gamelib.log holds one "not resumed (not-regular)" line, no gamelib.log line contains the victim path, the capture path, the pid or "secret", and the victim is untouched
    - a_capture_readable_by_others_is_not_resumed (unix): a regular capture of ours at mode 0644 gives "not resumed (insecure)" and RE_ADOPTED_LINE
    - a_capture_shorter_than_its_offset_is_not_resumed: a 3-byte capture and offset 10 give "not resumed (short)" and RE_ADOPTED_LINE
    - two_captures_of_one_sideload_launch_are_not_resumed: plant_captures (both arms) with offset 0 gives "not resumed (ambiguous)" and RE_ADOPTED_LINE
    - A record with captureOffset null (every existing readopt test) gets RE_ADOPTED_LINE and no "not resumed" line, so the existing suite is unchanged
    - a_version_1_record_reads_with_no_capture_offset: a version-1 JSON without the key reads Ok with version == RECORD_VERSION and capture_offset None; the_reader_refuses_a_wrong_version now plants RECORD_VERSION + 1
    - capture.rs unit a_capture_passes_the_resume_checks_only_when_it_is_its_writers: a create_capture file of ours opens at an offset up to its length and is short past it; a symlink to a victim is not-regular and the victim is untouched; a folder is not-regular; mode 0644 is insecure (unix)
    - capture.rs unit the_tail_hands_on_offsets_at_character_boundaries: over "ab" plus the first byte of "é", tail_file reports 2, not 3; once the rest and "cd" arrive it reports 6; its last report equals what it returns
  </behavior>
  <action>
Write the tests first, as named in the behavior block, and run them red. They go in `tests/readopt.rs` and in
`capture.rs`'s test module. In `tests/readopt.rs`:
- Give `Lines` a `game: Mutex<Vec<String>>` and a `game()` reader. `submit` pushes each entry's text in order: an
  `Entry::Raw`'s text and an `Entry::Line`'s `msg`. Import `gamelib_log::Entry`.
- Build the new tests' contexts as `ctx_over(&home).with_log_sink(lines.clone())`, as the cap test does.
- Add a helper `plant_resumable(home, app, bytes)`. It creates only `capture_file(&app_folder(home),
  RunnerName::Sideload, app)` with `create_capture`, then writes the bytes (an existing file keeps its 0600).
- End every new test that leaves a game adopted the way `an_adopted_game_keeps_its_capture_when_gamelib_closes_first`
  does: cancel the token, then `wait_async` until no game runs.
- Add `capture_offset: None` to `sample()` and `running_record`.

Then implement:

record.rs (DD-1, DD-2):
- `RECORD_VERSION` becomes 2, documented as the version that added `captureOffset`.
- Add `pub const OLDEST_RECORD_VERSION: u32 = 1`.
- `LaunchRecord` gains `#[serde(default)] pub capture_offset: Option<u64>,` after `after_script`, with DD-1's
  meaning as its doc comment.
- `read_record` accepts a `version` in `OLDEST_RECORD_VERSION..=RECORD_VERSION` and still answers `Version` for
  any other. After decoding, it normalizes a version-1 record to `version = RECORD_VERSION` and
  `capture_offset = None`.
- `record_game_spawn` writes `capture_offset: None` in this task, so a live launch keeps today's behaviour; Task 2
  sets it.
- Update the module doc's Files paragraph (versions) and the unit `sample()`.

capture.rs (DD-3, DD-4, DD-6):
- `pub enum ResumeRefusal { Missing, Ambiguous, NotRegular, Insecure, Short, Io }`, with `word()` answering the six
  words in DD-4.
- `pub fn open_resumable(path: &Path, offset: u64) -> Result<std::fs::File, ResumeRefusal>`, per DD-4. Copy
  `read_record`'s unix block shape: `libc::O_NOFOLLOW` through `OpenOptionsExt::custom_flags`, and `geteuid` with
  its SAFETY comment.
- `pub fn resumable_capture(app_folder: &Path, runner: RunnerName, app_name: &str, offset: u64) ->
  Result<std::fs::File, ResumeRefusal>`, per DD-3, over `capture_files_of_launch`.
- Move `tail`'s seek-and-read loop into `pub async fn tail_file<F, G>(file: tokio::fs::File, offset: u64,
  on_chunk: F, on_offset: G, done: watch::Receiver<bool>) -> u64` (with `G: FnMut(u64)`). It calls `on_offset`
  with the delivered offset (position minus `pending.len()`) after a read that handed text on, on each idle poll,
  and once at the end with the final position. Its returned value is unchanged.
- `tail` keeps its signature for now. It opens as it does today and delegates with a no-op `on_offset`.
- Add a lifecycle sentence to the module doc: a re-adopted game's capture is read only through `open_resumable`.

readopt.rs (DD-8, DD-9):
- Add `RE_ADOPTED_RESUMED_LINE` with DD-9's exact text. Keep `RE_ADOPTED_LINE` byte for byte, and document it as
  the D-09 fallback.
- In `adopt`, decide the resume as DD-8 says, before the line is written. Pass `resume: Option<(std::fs::File,
  u64)>` to `watch`. The warning goes through `general(ctx, Level::Warning, ...)` with the refusal word only.
- In `watch`, build the done channel with `tokio::sync::watch::channel` spelled out in full (the fn is itself named
  `watch`). The tail future runs `capture::tail_file(tokio::fs::File::from_std(file), offset, |text|
  log.write_raw(text, false), |_| {}, finished)` for a resume, and answers `true` at once with no resume. Race it
  against `token.cancelled()` in a `biased` select, so it answers `false` when the token cut it. Join it with
  `wait_for_end(&adopted, &token)` followed by `done.send(true)`.
- If the game is not over, or the tail did not drain, return exactly as the shutdown return does today: nothing
  signalled, the record and the file kept.
- Leave the rest of the watch as it is, so `finish_session`, then `discard_launch_captures`, then the branches, all
  run after the drain.
- Rewrite the module doc's capture paragraph: what resumes, the checks, the fallback, the drain-before-removal
  order, and the token's no-drain stop.
- The only new `gamelib.log` line is the refusal warning. Add no other line.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test readopt resume 2>&1 | grep -cE '^test result: ok\. ([5-9]|[1-9][0-9]+) passed'   # THE TRACER plus the four fallbacks; no readopt test name contains "resume" at HEAD, so it reports 0 passed [HEAD=0 EXPECT>=1] (5 on unix; Windows skips the 2 unix-only fallbacks)</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test readopt   # the whole readopt suite: every existing record has captureOffset null and still gets RE_ADOPTED_LINE</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test readopt version 2>&1 | grep -cE '^test result: ok\. ([2-9]|[1-9][0-9]+) passed'   # the version-1 read and the wrong-version refusal [HEAD=0 EXPECT>=1] (HEAD has 1 such test)</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib game::   # capture (checks, offsets at character boundaries, the existing tail tests) and record unit tests</automated>
    <automated>grep -c 'pub const RECORD_VERSION: u32 [=] 2;' src-tauri/crates/gamelib-launch/src/game/record.rs   # [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c 'pub capture_offset: Option<u64>,' src-tauri/crates/gamelib-launch/src/game/record.rs   # [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c 'O_NOFOLLOW' src-tauri/crates/gamelib-launch/src/game/capture.rs   # the resume open never follows a link [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c 'No further output of this session is captured.' src-tauri/crates/gamelib-launch/src/game/readopt.rs   # the D-09 fallback line is unchanged [HEAD=1 EXPECT>=1 GUARD MUTATION: changing one character of RE_ADOPTED_LINE prints 0]</automated>
    <automated>grep -v '^ *//' src-tauri/crates/gamelib-launch/src/game/readopt.rs | grep -c 'not resumed ('   # the one new gamelib.log line [HEAD=0 EXPECT>=1]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings</automated>
    <!-- prettier: every path this task writes is .rs. `npx prettier --file-info src-tauri/crates/gamelib-launch/src/game/readopt.rs` reports { "ignored": false, "inferredParser": null } (measured at planning), so `--check` would only exit 2 on "No parser could be inferred". Omitted as vacuous-by-error; rustfmt above is this task's formatter check. -->
  </verify>
  <done>A re-adopted game with a recorded offset and a capture file that passes the checks gets its later output in its per-game log under the resumed line. The tail drains before the file is removed. A swapped, foreign-mode, short or ambiguous capture gets the unchanged D-09 line and one fixed refusal word in gamelib.log. Version-1 records still read. readopt, unit, fmt and clippy are green. Committed as `feat(quick-261128-vqs): resume a re-adopted game's log from its capture file`, the message ending with the two attribution lines below.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: the live tailer keeps the record's offset current at a bounded cadence, end to end through a real crash and re-adoption</name>
  <files>src-tauri/crates/gamelib-launch/src/game/capture.rs, src-tauri/crates/gamelib-launch/src/game/record.rs, src-tauri/crates/gamelib-launch/src/funnel/session.rs, src-tauri/crates/gamelib-launch/src/funnel/log.rs, src-tauri/crates/gamelib-launch/src/runner/stream.rs, src-tauri/crates/gamelib-launch/src/runner/call_runner.rs, src-tauri/crates/gamelib-launch/src/runner/wine_command.rs, src-tauri/crates/gamelib-launch/tests/stub_game.rs</files>
  <read_first>session.rs (whole); log.rs 85-140; stream.rs 75-105; call_runner.rs 380-450, 550-660; wine_command.rs 185-235, 440-530; stub_game.rs 115-150 (Recorded), 830-870 (StubGameHooks facts), 919-1000 (funnel_ctx_with, wait_for_record), 1101-1150 (the record test), 1510-1615 (force_quit_survival_then_re_adopt)</read_first>
  <behavior>
    - session.rs unit a_session_rewrites_its_record_for_a_capture_offset_only_when_it_tracks_one: replace_capture_offset answers None with no record kept, for a record whose capture_offset is None, for a quit-killed session, and for an offset not larger than the kept one; otherwise Some(path, record) carrying the new offset and the current members, and a following replace_members keeps that offset
    - record.rs unit the_offset_keeper_writes_at_once_then_at_most_once_a_period (on the keeper's pure decision, with synthetic Instants): the first advance is due at once; a second advance 1 s later is not due and is noted; one at CAPTURE_OFFSET_PERIOD after the last write is due; an unchanged offset is never due; flush answers the noted offset once and then nothing
    - capture.rs: tail passes on_offset through, and its two existing unit tests pass with a no-op
    - stub_game a_funnel_launch_writes_its_record_and_removes_it_at_the_end: with verboseLogs on, the record's capture_offset is Some
    - stub_game a_funnel_launch_with_its_game_log_off_records_no_capture_offset (new): with verboseLogs off (funnel_ctx_with settings), the record is written and its capture_offset is None
    - stub_game force_quit_survival_then_re_adopt (the real crash): before the kill the on-disk record reaches a captureOffset above 0; read after the kill, it is O; after adoption the game's log lines are exactly [(RE_ADOPTED_RESUMED_LINE, false)]; the observer gets no chunk; once the session has finished and the capture is gone, the raw entries before the final END_OF_LOG, joined, start with the capture's bytes from O on as read right after adoption
  </behavior>
  <action>
Write the tests first, as named in the behavior block, and run them red.

In `tests/stub_game.rs`:
- Make `StubGameHooks`'s facts read `"verboseLogs"` from its own `settings` (default true when absent), so
  `funnel_ctx_with(..., json!({ "verboseLogs": false }), false)` turns the game's log off. Every existing settings
  value already sets it true.
- In `force_quit_survival_then_re_adopt`, wait with `wait_until` until `read_record(&path)` answers a
  `capture_offset` above `Some(0)`, before `shell.kill()`.
- Replace the assertion that reads "the capture file is not tailed" with the behavior block's assertions. Keep the
  `recorded.chunks` emptiness check, reworded: the observer is not fed after re-adoption.

Then implement:
- funnel/log.rs: add `pub fn launch_log_target(app_name: &str, runner: RunnerName) ->
  Option<gamelib_core::paths::LogTarget>`, the `target_of` resolution `LaunchLog::open` does today, and make
  `LaunchLog::open` use it.
- runner/stream.rs: add `LogTargets::writes_to(&self, target: &LogTarget) -> bool`. It answers whether an enabled
  out has that target.
- funnel/session.rs (DD-6, DD-7): add `replace_capture_offset(&self, id, offset: u64) -> Option<(PathBuf,
  LaunchRecord)>` with DD-6's `None` cases. Add a `record_writes: Mutex<()>` field to `LaunchSessions` (still
  `Default`) and `pub fn lock_record_writes(&self) -> MutexGuard<'_, ()>`, built on the file's `lock` helper. Write
  the unit test.
- record.rs (DD-5, DD-6, DD-7):
  - Add `pub const CAPTURE_OFFSET_PERIOD: Duration = Duration::from_secs(5)`.
  - Add `pub struct CaptureOffsetKeeper` with `new(session: Option<SessionId>, start: u64)`, `report(&mut self, ctx:
    &LaunchCtx, offset: u64)` and `flush(&mut self, ctx: &LaunchCtx)`. Put the decision in a pure method that
    takes the offset and a `std::time::Instant`, so the unit test needs no context.
  - Add a private write `keep_capture_offset(ctx, id, offset) -> bool`. It holds `ctx.sessions.lock_record_writes()`
    across `replace_capture_offset` and `write_atomic`, logs `Launch record not updated (<word>)` on failure, and
    after a failure the keeper goes quiet for the run.
  - Make `refresh_members` and `mark_quit_killed` hold the same lock across their snapshot and their write.
  - `record_game_spawn(ctx, entry, logs_to: &dyn Fn(&LogTarget) -> bool)` sets `capture_offset` to
    `launch_log_target(&facts.app_name, facts.runner).is_some_and(|t| logs_to(&t)).then_some(0)`. Update its doc
    and the module doc's One writer paragraph.
- capture.rs: `tail` gains `on_offset: G` (after `on_chunk`) and passes it to `tail_file`. Update its two unit tests
  with `|_| {}`.
- call_runner.rs `execute_game`:
  - Pass `&|target| self.log_sanitizer.is_none() && lock(&self.targets).writes_to(target)` to `record_game_spawn`.
  - Build `let mut keeper = record::CaptureOffsetKeeper::new(session, 0)`, and give the tail
    `|offset| keeper.report(&self.ctx, offset)`.
  - In the `Ended::Shutdown` arm, call `keeper.flush(&self.ctx)` before its return (the tail has drained by then).
  - Add nothing on the `Finished` path: the session's normal end removes the record.
- wine_command.rs `run_game`: the same, with `&|target| lock(&shared.targets).writes_to(target)` (the Wine arm has
  no sanitizer), and the flush in the `Ended::Shutdown` arm.

No new task, timer, spawn or registrant: every report runs on the tail's own loop, and every write is one
`write_atomic`, as `refresh_members`'s is.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib -- keeper capture_offset 2>&1 | grep -cE '^test result: ok\. ([2-9]|[1-9][0-9]+) passed'   # the keeper's cadence and the session's replace; no lib test name contains either at HEAD [HEAD=0 EXPECT>=1]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test stub_game capture_offset 2>&1 | grep -cE '^test result: ok\. [1-9][0-9]* passed'   # the game log off records no offset [HEAD=0 EXPECT>=1]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test stub_game   # THE END-TO-END: a real funnel launch records its offset, the stand-in shell is SIGKILLed, the next start resumes exactly from it and drains before the removal</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_runner --test golden_wine_launch --test funnel --test readopt   # replays unchanged: on_offset reads nothing extra, and a run with no session keeps no keeper</automated>
    <automated>grep -v '^ *//' src-tauri/crates/gamelib-launch/src/runner/call_runner.rs | grep -c 'CaptureOffsetKeeper'   # [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -v '^ *//' src-tauri/crates/gamelib-launch/src/runner/wine_command.rs | grep -c 'CaptureOffsetKeeper'   # [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -v '^ *//' src-tauri/crates/gamelib-launch/src/game/record.rs | grep -c 'lock_record_writes()'   # refresh_members, mark_quit_killed and the keeper's write [HEAD=0 EXPECT>=3]</automated>
    <automated>grep -c 'pub fn launch_log_target' src-tauri/crates/gamelib-launch/src/funnel/log.rs   # [HEAD=0 EXPECT>=1]</automated>
    <automated>git diff --quiet -- src-tauri/Cargo.lock   # INVARIANT, not a deliverable: no crate enters or leaves (libc, tokio and serde are already dependencies) [HEAD exit 0, EXPECT exit 0]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets --target x86_64-pc-windows-gnu -- -D warnings   # host and the Windows cross-clippy (both arms and the unix-gated checks compile on Windows)</automated>
    <!-- prettier: every path this task writes is .rs; `npx prettier --file-info` reports "inferredParser": null for them (measured at planning on readopt.rs), so `--check` would only exit 2. Omitted; rustfmt above is the formatter check. -->
  </verify>
  <done>A live game run whose output goes to its game's log keeps the record's captureOffset current: at once on the first advance, then at most every 5 s, and once more when the shutdown leaves the game running. A run with its game log off records none. Every record rewrite goes under one lock. The real crash-and-re-adopt test resumes exactly at the recorded offset. stub_game, the golden replays, readopt, unit tests, fmt and host plus Windows clippy are green, and the lockfile is unchanged. Committed as `feat(quick-261128-vqs): keep a launch record's capture offset current as the tail reads`, the message ending with the two attribution lines below.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: a resumed tail keeps its record current and leaves its offset on shutdown; close the todo</name>
  <files>src-tauri/crates/gamelib-launch/src/game/readopt.rs, src-tauri/crates/gamelib-launch/tests/readopt.rs, .planning/todos/pending/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md, .planning/todos/completed/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md</files>
  <read_first>readopt.rs adopt and watch as Task 1 left them; tests/readopt.rs the Task 1 tracer test; .planning/todos/completed/2026-11-27-game-output-capture-files-are-never-removed.md (the Resolution style)</read_first>
  <behavior>
    - the_record_follows_a_resumed_tail: resumed at offset 7 over "before\n", "more\n" appended reaches the game's log and the on-disk record then reads captureOffset 12 (the first advance is written at once)
    - a_resumed_tail_stopped_by_the_shutdown_leaves_its_offset_in_the_record: after "more\n" and then "again\n" have both reached the game's log, cancelling the shutdown token ends the watch with the game alive; the record still exists, says running, and reads captureOffset 18; the capture file still exists
    - Every Task 1 readopt test still passes unchanged
  </behavior>
  <action>
Write the two tests first, in `tests/readopt.rs`, with Task 1's `plant_resumable` and `Lines.game`. Run them red.

Then, in `readopt.rs` `watch`:
- For a resume, build `let mut keeper = CaptureOffsetKeeper::new(Some(session.id()), offset)` and hand the tail
  `|offset| keeper.report(&ctx, offset)` in place of Task 1's no-op. The adopted session's kept record is the one
  read from disk, so `replace_capture_offset` finds it. A record with no offset never gets a keeper.
- On the return taken when the game is not over or the tail did not drain, call `keeper.flush(&ctx)` first (DD-6),
  so the next start resumes where this one stopped.
- Nothing else in the watch changes.
- In the module doc, drop the sentence that points at the pending resume todo, since this task closes it. Keep the
  drain-before-removal sentence, and add the offset-keeping sentence.

Close the todo:
- `git mv .planning/todos/pending/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md`
  to `.planning/todos/completed/`, keeping the file name and its three triage keys as they are.
- Append `## Resolution (2026-11-28, quick 261128-vqs)`, written in the style of the t6t todo's Resolution. It
  covers, each briefly:
  - what resumes and where the output goes (DD-8, DD-9);
  - the field and the version bump with its reason (DD-1, DD-2);
  - how the live and resumed tails report, the 5 s cadence, the flush, and the at-most-about-5-s overlap after a
    crash (DD-6);
  - the write lock and the D-31 race it closes (DD-7);
  - the checks, the exactly-one-candidate rule and the six refusal words, with the D-09 fallback (DD-3, DD-4);
  - that only a run whose game log was on records an offset (DD-5);
  - what stays as it was: output still in the log writer's channel at a crash instant is lost, as before; the live
    arms still drain on shutdown; a large catch-up can meet the log writer's bounded channel, whose drops it counts;
  - that the 0755 folder todo stays open and is not entangled.

Run `graphify update .` after the code changes (graphify-out is gitignored, so this is a local refresh only).
Stage only this plan's paths. Other `.planning` files are dirty from other work, so commit through
`node ~/.claude/gsd-core/bin/gsd-tools.cjs commit "<msg>" --files <paths>`, never with a bare path argument.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test readopt resumed_tail 2>&1 | grep -cE '^test result: ok\. 2 passed'   # both new tests ran; no test name contains "resumed_tail" at HEAD or after Task 1 [HEAD=0 EXPECT>=1]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch   # THE WHOLE CRATE: golden replays, readopt, stub_game (the real crash and re-adopt), unit tests</automated>
    <automated>grep -v '^ *//' src-tauri/crates/gamelib-launch/src/game/readopt.rs | grep -c 'CaptureOffsetKeeper'   # [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c 'owns the idea of resuming' src-tauri/crates/gamelib-launch/src/game/readopt.rs   # the module doc no longer points at an open todo [HEAD=1 EXPECT==0]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets --target x86_64-pc-windows-gnu -- -D warnings</automated>
    <automated>test ! -e .planning/todos/pending/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md && grep -c '^## Resolution (2026-11-28, quick 261128-vqs)' .planning/todos/completed/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md   # [HEAD: the pending file exists, so this exits 1; EXPECT>=1]</automated>
    <automated>pnpm -s planning-gates 2>&1 | grep -c '^12/12 planning gates passed.$'   # the moved todo keeps its triage keys [HEAD=1 EXPECT>=1 GUARD MUTATION: a copy of the todo with its severity/platform/ready keys stripped turns todo-frontmatter-gate.py red and this prints 0]</automated>
    <automated>out=$(git status --porcelain -- .planning/todos/pending/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md .planning/todos/completed/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md) && test -z "$out"   # after the commit, both sides of the move are committed [HEAD exits 0 only vacuously, since the completed file does not exist; run it after the test ! -e gate above]</automated>
    <!-- prettier: the .rs paths report "inferredParser": null (rustfmt checks them above); the todo paths are under .planning, which `npx prettier --file-info` reports { "ignored": true, "inferredParser": null } for (measured at planning on the pending todo), so `--check` over them is vacuous. Omitted, with the Resolution hand-matched to the t6t todo's. -->
  </verify>
  <done>A resumed tail keeps its record's offset current and leaves in the record the offset it reached when GameLib closes first. The whole gamelib-launch crate is green, with the golden replays unchanged. rustfmt and host plus Windows clippy are clean. The todo is in completed/ with its Resolution, and planning-gates is 12/12. Committed as `fix(quick-261128-vqs): a resumed tail keeps its record current; close the todo`, the message ending with the two attribution lines below.</done>
</task>

</tasks>

Every commit message in this plan ends with these two lines:

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_013cjweDcMQFinDXeieZgn1d

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| launches/ folder -> re-adoption | The record and the capture file are read by the next start; their content and type are only a claim |
| game process -> capture file -> per-game log | Raw, unsanitized game output is copied into the player's per-game log |
| record -> gamelib.log | Re-adoption's diagnostics must not echo a record's fields or the file's text |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261128-vqs-01 | Information Disclosure | a capture path swapped for a symlink (or another file) that re-adoption would tail into the game log | high | mitigate | `open_resumable`: `symlink_metadata` regular-file check, `O_NOFOLLOW` open, and the opened handle checked as a regular file, owned by `geteuid`, mode exactly 0600, at least the offset long; that handle is the one tailed. Tests: symlink with an untouched victim, 0644, short, ambiguous (Task 1) |
| T-261128-vqs-02 | Information Disclosure | a resumed tail writes game output into a log the player turned off | medium | mitigate | An offset is recorded only when the live run wrote, unsanitized, to the game's own launch-log target (`launch_log_target` + `writes_to`); otherwise `None` and the D-09 fallback. Test: verboseLogs off records no offset (Task 2) |
| T-261128-vqs-03 | Information Disclosure | the new gamelib.log refusal line | low | mitigate | Fixed text plus one of six refusal words; no path, pid, name or captured text. The swapped-file test asserts no gamelib.log line contains the victim path, the capture path, the pid or the planted text (Task 1) |
| T-261128-vqs-04 | Tampering | a stale keeper snapshot landing over the quit-kill's `quitKilled` rewrite, losing the owed after-script (D-31) | medium | mitigate | One record write lock held across snapshot and write by `refresh_members`, `mark_quit_killed` and the keeper (DD-7, Task 2); grep gate counts the three holders |
| T-261128-vqs-05 | Denial of Service | a build from before this change deleting a version-2 record as undecodable | low | mitigate | `RECORD_VERSION` 2, so an older reader answers `Version` and leaves it; the new reader accepts 1 and 2 (DD-2, Task 1 test) |
| T-261128-vqs-06 | Denial of Service | a catch-up over a large backlog holds the exit or floods the log writer | low | mitigate (exit) / accept (flood) | The resumed tail stops at once on the shutdown token with no drain, and the flush records where it stopped (DD-8, Task 3 test). A flood meets `gamelib_log`'s bounded channel, which drops and counts entries as for any burst |
| T-261128-vqs-07 | Denial of Service | record rewrites on every chunk of a chatty game | low | mitigate | First advance at once, then at most one rewrite per 5 s, none for a silent game, quiet after a failed write (DD-6, Task 2 unit test) |
| T-261128-vqs-SC | Tampering | cargo dependency change | low | accept | No install and no new crate (`libc`, `tokio`, `serde` already used here); the `git diff --quiet -- src-tauri/Cargo.lock` invariant gate (Task 2) proves it |
</threat_model>

<verification>
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch` is green, with the golden replays unchanged.
- Host and x86_64-pc-windows-gnu clippy run with `-D warnings` and are clean, and rustfmt is clean.
- Resume: a recorded offset plus a capture that passes the checks resumes under `RE_ADOPTED_RESUMED_LINE` and
  drains before the removal. The real crash test resumes exactly at the offset the live run recorded.
- Fallback: a symlink, 0644, short or ambiguous capture, or no offset, gets `RE_ADOPTED_LINE` and nothing tailed.
- Offsets: Some(0) at spawn only with the game log on; the first advance at once, then at most every 5 s; flushed on
  shutdown in both live arms and the resumed tail; every rewrite under one lock.
- `pnpm -s planning-gates` reports 12/12.
</verification>

<success_criteria>
- A game that outlives a crashed GameLib has no hole in its per-game log beyond at most a few seconds repeated.
- Re-adoption never reads a capture file that is not its writer's, and never logs output the player turned off.
- Nothing new reaches gamelib.log beyond one fixed line with a refusal word.
- The record stays readable across the version bump in both directions without a live record being deleted.
</success_criteria>

<output>
Create `.planning/quick/261128-vqs-resume-log-capture-for-a-re-adopted-game/261128-vqs-SUMMARY.md` when done
</output>
