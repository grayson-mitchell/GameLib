---
phase: quick-261128-dth
plan: 01
type: execute
wave: 10
depends_on:
  - "261128-dt7"
  - "261128-dt8"
  - "261128-dt9"
  - "261128-dta"
  - "261128-dtb"
  - "261128-dtc"
  - "261128-dtd"
  - "261128-dte"
  - "261128-dtf"
  - "261128-dtg"
files_modified:
  - src-tauri/crates/gamelib-launch/src/funnel/session.rs
  - src-tauri/crates/gamelib-launch/src/game/record.rs
  - src-tauri/crates/gamelib-launch/src/game/readopt.rs
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/tests/readopt.rs
  - src-tauri/crates/gamelib-launch/tests/stub_game.rs
  - .planning/todos/pending/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md
  - .planning/todos/completed/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md
files_deleted:
  - .planning/todos/pending/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md
autonomous: true
requirements:
  - "quick:261128-dth"

estimate:
  tokens: 80000
  raw_tokens: 80000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A re-adopted game with no after script (its record's `afterScript` is null), ended by the quit's kill (`kill_all`), has its record file removed by the time its watch finishes. Its play time is recorded once at the kill (`lastPlayed` falls between the two instants around `kill_all`). `gamelib.log` gets exactly one line `stubapp was ended by the quit` and no line containing `after script is owed`. The next start (`start(&ctx)`) reads no record (report 0/0/0/0), and `lastPlayed`/`totalPlayed` do not change"
    - "A funnel launch with no after script, ended by the quit's kill, has no record left when the funnel answers. Play time is recorded at the kill. `gamelib.log` gets exactly one line ending `(stubapp) was ended by the quit` and no line containing `after script is owed`"
    - "A launch that does owe an after script is unchanged on both paths (D-31). Its record stays on disk as `quitKilled` with the kill time and the script, and the next boot runs the script. Its line is still `... was ended by the quit; its after script is owed to the next start`, exactly once. The two existing quit-kill tests assert that exact line now"
    - "The removal happens at the kill, inside the kill hook, before any tail reads the session. It is one bounded regular-file delete (`remove_record`) inside the 5 s exit budget: no new spawn, task, timer or exit work. A failed removal is one fixed `gamelib.log` line naming no path"
    - "A record an earlier build left as `quitKilled` with no after script (the one on the reporting machine) is still removed by the next start's `owed_script` `None` arm, with nothing recorded"
    - "No golden fixture changes: no recorded funnel case drives the quit-kill. `--test funnel`, `--test single_flight` and `--lib funnel::` keep their PRE counts. `--test readopt` is PRE+1 and `--test stub_game` is PRE+1"
    - "The todo has moved from `.planning/todos/pending/` to `.planning/todos/completed/` by `git mv`, and gained a `## Resolution (quick 261128-dth, 2026-11-28)` section"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/funnel/session.rs
      provides: "`QuitKilledRecord { Owed(PathBuf, LaunchRecord), OwesNothing(PathBuf) }`, the answer of `quit_killed_record`. A record with no after script is taken from the session and answered `OwesNothing`. `LaunchSessions::owes_after_script(id)` and `SessionGuard::owes_after_script()`. The module doc, the `QuitHook` doc and `finish`'s doc are rewritten"
      contains: "QuitKilledRecord::OwesNothing("
    - path: src-tauri/crates/gamelib-launch/src/game/record.rs
      provides: "`mark_quit_killed` rewrites an owed record as `quitKilled` and removes one that owes nothing. The `RecordState` and module docs are rewritten"
      contains: "Launch record not removed"
    - path: src-tauri/crates/gamelib-launch/src/game/readopt.rs
      provides: "The adopted game's quit-killed tail names an owed script only when `session.owes_after_script()`. The module doc, the tail comment and the `owed_script` `None` comment are rewritten"
      contains: "session.owes_after_script()"
    - path: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      provides: "The funnel's quit-killed tail names an owed script only when `session.owes_after_script()`. Its comment and `begin_session`'s doc are rewritten"
      contains: "session.owes_after_script()"
    - path: src-tauri/crates/gamelib-launch/tests/readopt.rs
      provides: "`the_quit_kill_of_an_adopted_game_with_no_after_script_removes_its_record`, and the exact owed line in `the_quit_kill_of_an_adopted_game_records_playtime_at_the_kill`"
      contains: "the_quit_kill_of_an_adopted_game_with_no_after_script_removes_its_record"
    - path: src-tauri/crates/gamelib-launch/tests/stub_game.rs
      provides: "`quit_kill_through_the_funnel_of_a_game_with_no_after_script_removes_its_record`, and the exact owed line in `quit_kill_through_the_funnel_records_playtime_and_owes_the_after_script`"
      contains: "quit_kill_through_the_funnel_of_a_game_with_no_after_script_removes_its_record"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/ctx.rs
      to: src-tauri/crates/gamelib-launch/src/game/record.rs
      via: "the registry's kill observer (KillCause::QuitAll) -> LaunchSessions::quit_killed -> the session's QuitHook (begin_session in run.rs) -> record_session_playtime, then record::mark_quit_killed -> quit_killed_record answers Owed (write_atomic as quitKilled) or OwesNothing (remove_record)"
      pattern: "QuitKilledRecord::"
    - from: src-tauri/crates/gamelib-launch/src/game/readopt.rs
      to: src-tauri/crates/gamelib-launch/src/funnel/session.rs
      via: "watch: session.quit_killed() -> session.owes_after_script() picks the line; the kill hook has already run (finish_session waits on the kill's gate), and the answer is the same before or after it"
      pattern: "owes_after_script\\(\\)"
    - from: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      to: src-tauri/crates/gamelib-launch/src/funnel/session.rs
      via: "lead's quit-killed branch: session.quit_killed() -> session.owes_after_script() picks the line; release, recent_add and done are unchanged"
      pattern: "owes_after_script\\(\\)"
---

<objective>
A launch the quit's kill ended, with no after script, owes nothing. Its record is removed at the kill, as `finish()`
would, and its `gamelib.log` line no longer claims a script is owed. The record and the present wording stay only when
a script really is owed. This holds on both quit-kill paths: the re-adopted game's watch (`game/readopt.rs`, the path
the todo was found on) and the funnel's own quit-killed tail (`funnel/run.rs`, which the todo asks to check, and which
has the same wording). Then close the todo.

What the code does today (measured at `a832fa684`; dt7 to dtf have shifted line numbers in `run.rs`, and dtc edited
`readopt.rs` and `session.rs`, so find each spot by its text):
- The quit's kill: `ctx.rs` (about line 98) sets the registry's kill observer. On `KillCause::QuitAll` it calls
  `sessions.quit_killed(runner, key)`. That marks the session and runs its `QuitHook`, which `begin_session` in
  `run.rs` builds. The hook records play time (`record_session_playtime`), then calls `record::mark_quit_killed`.
- `record.rs` `mark_quit_killed` (about 358) asks `ctx.sessions.quit_killed_record(id, killed_at_ms)`
  (`session.rs` about 170). That marks the kept record `QuitKilled` with the kill time, whatever its `after_script`
  is, and `mark_quit_killed` rewrites the file with `write_atomic`.
- `SessionGuard::finish` is the only thing that removes a record. `take_path_to_remove` answers `None` for a
  quit-killed session, so a quit-killed record always stays (88.3-07).
- `readopt.rs` `watch` (about 457-469): `if session.quit_killed()` writes
  `"{app_name} was ended by the quit; its after script is owed to the next start"` unconditionally.
- `run.rs` `lead` (about 667-686, under the `D-31:` comment): `if session.quit_killed()` writes
  `"{title} ({app_name}) was ended by the quit; its after script is owed to the next start"` unconditionally.
- The next start: `readopt.rs` `owed_script`'s `let Some(args) = record.after_script.clone() else` arm removes a
  `quitKilled` record with no script, recording nothing. That is why SOMA's record went at the next start.
- `launch_script_args(ScriptStage::After, ..)` answers `None` when `afterLaunchScriptPath` is absent or `""`. So
  SOMA's session, and its record, carried `afterScript: null`.

The fix (the todo's Idea, within D-31):
- D-31 (88-CONTEXT) marks a quit-killed record "so the next boot runs the after-launch script". A launch with no
  script has nothing for the next boot to run. So D-31 is kept wherever a script exists, and the no-script record is
  removed.
- `quit_killed_record` answers one of two things:
  - `Owed(path, record)`: the record carries an after script. It is marked as today, and `mark_quit_killed` rewrites
    it;
  - `OwesNothing(path)`: it carries none. The session's kept record is taken (set to `None`), and
    `mark_quit_killed` removes the file with `remove_record`.
- "Owed" is the record's `after_script`, not the session facts'. A record written without its script (too large)
  cannot run it at the next start either, so it owes nothing there.
- Each tail picks its line from `owes_after_script()`: the session is quit-killed and its kept record carries an
  after script. Before the hook runs, the kept record is still the spawn's; after it, it is the marked record or
  `None`. Either way the answer is the same, so there is no ordering race on the line.
- A session whose record was never written answers `false`, and its line makes no owed claim. Nothing is on disk for
  the next start to run.

Built on dt7 to dtf (all run first, on the same checkout):
- dtc changed `record_session_playtime`'s parameters and its two calls: the quit hook in `begin_session` and the
  re-adopted game's end in `readopt.rs`. It also rewrote the `SessionFacts` field docs. This plan does not touch those
  calls, the hook's closure body or those field docs.
- dtd changed the `launch_facts` doubles in `tests/stub_game.rs`. `funnel_ctx_with`'s signature and the
  `{ "verboseLogs": true }` settings `funnel_ctx` passes are unchanged by it, and this plan reuses both.
- dt7 to dtb and dtf edited other parts of `lead` and the tail. This plan touches only the quit-killed branch and
  `begin_session`'s doc comment.
- dt7's `end_before_launch`/`case_named`/`release_tail` helpers live in `tests/funnel.rs`, which this plan does not
  touch: no recorded funnel case drives the quit-kill.

Purpose: `gamelib.log` names a script only when one exists. No record is left on disk for a launch that owes nothing.
Output: the re-adopted path with its test (commit 1), the funnel's tail with its test (commit 2), then the todo closed
(commit 3).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md
@.planning/quick/261128-dtc-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-tot/261128-dtc-PLAN.md
@src-tauri/crates/gamelib-launch/src/funnel/session.rs
@src-tauri/crates/gamelib-launch/src/game/record.rs
@src-tauri/crates/gamelib-launch/src/game/readopt.rs

Host and tree facts (encode, do not rediscover):
- Windows host, Git Bash, sequential on `main`, no worktree. dt7 to dtg have landed before this runs, and another
  session may commit at the same time.
- The tree holds unrelated untracked files (`.planning/debug/*`, `.planning/quick-batches/`, other quick dirs,
  another pending todo). Stage and commit explicit paths only. Never `git add -A`, `git add .` or `git commit -a`.
  Commit with the paths as a pathspec (`git commit -m ... -- <paths>`).
- Never `git checkout -- <file>`: the husky post-checkout hook runs `pnpm i`. To revert a file use
  `git show HEAD:<path> > <path>`.
- `python3` on this host is the Microsoft Store stub. Use `python -I` (or `node -e`).
- `tests/readopt.rs` (17 tests here; three more are `#[cfg(unix)]`) and `tests/stub_game.rs` (15 here; one more is
  `#[cfg(unix)]`) run on this host. Both existing quit-kill tests have no cfg gate and pass here. Nothing in this plan
  is owed to CI alone.
- Rust shutdown contract (CLAUDE.md, `gamelib-conventions`): no new spawn, task, timer or exit work. The kill hook
  already runs inside the 5 s exit budget. It now does one `remove_record` (a `symlink_metadata` and a
  `remove_file` of the one computed path) in place of one `write_atomic`, which is fewer operations.
- `gamelib.log` lines carry no path, pid or captured text. The new lines are fixed text with the app name (and in the
  funnel the title), as the present lines are, plus a fixed `RecordError::word()`.

Measured at `a832fa684` (before dt7):
- `--test readopt` 17 passed, `--test stub_game` 15, `--lib funnel::` 22, `--lib game::record` 3 (two of its five
  tests are unix-only).
- clippy (`+1.99.1`, `-D warnings`) exit 0, `cargo fmt --check` exit 0, `pnpm -s planning-gates` 12/12.
- Expected after the siblings: `--test readopt` 17 and `--test stub_game` 15 (dtc and dtd keep them). `--test funnel`
  and `--test single_flight` are whatever dtf left. Measure all of them again before editing (PRE below) and record
  them in SUMMARY.

Prettier facts (`npx prettier --file-info`, measured at `a832fa684` for this plan):
- `session.rs`, `record.rs`, `readopt.rs`, `run.rs`, `tests/readopt.rs` and `tests/stub_game.rs` report
  `{"ignored":false,"inferredParser":null}`. There is no parser for `.rs`, and `--check` would exit 2.
- The pending and the completed todo path report `{"ignored":true,"inferredParser":null}`.
- So no `npx prettier --check` is written into these verify blocks: it would fail, or be a green that proves nothing.
  `cargo fmt --check` is the `.rs` formatter check, and a `--file-info` loop proves the claim.

Source coverage:

| Source | Item | Covered by |
|--------|------|------------|
| GOAL (todo Problem) | The re-adopted game's line names a script that does not exist | Task 1 (`readopt.rs` picks the line from `owes_after_script()`; the new readopt test asserts the short line and no owed line) |
| GOAL (todo Problem) | The record stays on disk until the next start | Task 1 (`quit_killed_record` answers `OwesNothing`, `mark_quit_killed` removes the file at the kill) |
| GOAL (todo Problem) | Only `finish()` removes a record (88.3-07) | Task 1 (the kill hook removes a record that owes nothing; `finish` and `take_path_to_remove` are unchanged) |
| GOAL (todo Problem) | The funnel's own quit-kill tail in `funnel/run.rs` has the same wording | Task 2 (the same choice in `lead`'s branch; the new stub_game test) |
| GOAL (todo Idea) | Remove the record at the kill and log `{app_name} was ended by the quit` | Tasks 1 and 2 |
| GOAL (todo Idea) | Keep the record and the present wording only when a script is owed | Tasks 1 and 2 (`Owed` unchanged; both existing quit-kill tests now assert the exact owed line once) |
| GOAL (constraint) | Play time is not re-recorded at the next start | Task 1 (the new readopt test runs `start(&ctx)` after the kill: report 0/0/0/0, `lastPlayed`/`totalPlayed` unchanged) |
| GOAL (constraint) | The removal is one bounded file operation inside the 5 s budget | Task 1 (`remove_record`, inside the existing hook; no task, timer or spawn) |
| GOAL (constraint) | `gamelib.log` lines carry no path, pid or captured text | Tasks 1 and 2 (fixed text; `Launch record not removed ({word})`) |
| GOAL (todo `files:`) | `readopt.rs`, `run.rs`, `record.rs` | Tasks 1 and 2, with `session.rs` |
| CONTEXT (D-31, 88-CONTEXT) | The record is marked so the next boot runs the after script | Kept for every record that carries one (`Owed`); the existing owed-path tests stay green |
| CONTEXT (planner brief) | Golden-delta convention, reuse earlier helpers | No recorded case drives the quit-kill, so no delta and no fixture edit; reuses `funnel_ctx_with`, `ran_the_after_script`, `last_played`, `spawn_idle_game`, `running_record`, `Lines` |
| CONTEXT (planner brief) | Move the todo to `completed/` | Task 3 (`git mv` plus `## Resolution`) |
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A quit-killed re-adopted game that owes no after script has its record removed at the kill and is not logged as owed</name>
  <files>src-tauri/crates/gamelib-launch/src/funnel/session.rs, src-tauri/crates/gamelib-launch/src/game/record.rs, src-tauri/crates/gamelib-launch/src/game/readopt.rs, src-tauri/crates/gamelib-launch/tests/readopt.rs</files>
  <precondition>dtc, dtd and dtf have landed: `.planning/todos/completed/` holds `2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md`, `2026-11-28-launch-funnel-reads-the-global-and-game-settings-three-to-five-times.md` and `2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md` (`test -f` on each); halt if not.</precondition>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/funnel/session.rs: the whole file (about 330 lines, as dtc left it), above all the module doc, `QuitHook`, `quit_killed_record`, `quit_killed`, `is_quit_killed`, `take_path_to_remove`, `SessionGuard` and its `finish`.
    - src-tauri/crates/gamelib-launch/src/game/record.rs: the module doc (lines 1-16), `RecordState` (66-73), `remove_record` (278-287), `warn`, `mark_quit_killed` (357-365).
    - src-tauri/crates/gamelib-launch/src/game/readopt.rs: the module doc (lines 1-32), `owed_script`, and `watch` from `if session.quit_killed() {` to the end of that block. Read the `record_session_playtime(` call after it only to leave it alone (dtc's).
    - src-tauri/crates/gamelib-launch/src/ctx.rs lines 94-103 (the kill observer). Read only.
    - src-tauri/crates/gamelib-launch/tests/readopt.rs lines 525-711 (`Lines`, `lines_with`, `now_ms`, `marker_script`, `script_host`, `after_script`, `running_record`, `write_record`, `spawn_idle_game`, `stored`) and 927-967 (`the_quit_kill_of_an_adopted_game_records_playtime_at_the_kill`, the test to copy).
  </read_first>
  <behavior>
    The strengthened existing test `the_quit_kill_of_an_adopted_game_records_playtime_at_the_kill`:
    - Build its context with a `Lines` sink: `let lines = Arc::new(Lines::default());` and
      `ctx_over(&home).with_log_sink(lines.clone())`, as `the_boot_scan_stops_at_its_record_cap_and_its_deadline`
      does. Everything else it does and asserts stays.
    - Add, after the watch has finished: `lines_with(&lines, "stubapp was ended by the quit; its after script is owed to the next start")`
      is exactly 1. This pins D-31's present wording for a launch that owes a script.

    New test `the_quit_kill_of_an_adopted_game_with_no_after_script_removes_its_record`, placed right after it:
    - Setup:
      - `FakeHome::new("readopt-quit-noscript-")`, a `Lines` sink as above, `Strays`;
      - `spawn_idle_game`, then `write_record(&home, &running_record("stubapp", pid, stamp))`. `running_record`
        already has `after_script: None`, as SOMA's had.
    - Adopt: `start(&ctx).adopted` is 1. No script host is needed.
    - Kill: `t0 = now_ms()`, `ctx.registry.kill_all(&ctx.engine.shutdown).await` is 1, then `t1 = now_ms()`. Wait for
      `!probe::is_alive(pid)`, then for `!ctx.registry.games_running() && ctx.sessions.is_empty()`, as the copied
      test does.
    - The record: `!path.exists()`, with a message saying a quit-kill that owes no after script removes the record
      at the kill.
    - The play time, once at the kill:
      - `stored(&home, "stubapp", "lastPlayed")` is a string `s`, and `iso_string(t0) <= s <= iso_string(t1)` (the
        ISO strings are fixed-width, so they order as the instants do);
      - `stored(.., "totalPlayed")` is `Some`.
      Keep both values.
    - The line:
      - exactly one of `lines.general()` equals `stubapp was ended by the quit`;
      - `lines_with(&lines, "after script is owed")` is 0. Do not match on the bare word `owed`: "followed" contains
        it.
    - The next start owes nothing and records nothing:
      - `let again = start(&ctx);` and `(again.adopted, again.removed, again.owed_scripts, again.skipped)` is
        `(0, 0, 0, 0)`;
      - `lastPlayed` and `totalPlayed` equal the kept values.
    - At HEAD this fails on the record assertion: the kill rewrites the record as `quitKilled`.

    RED and GREEN:
    - RED: at the code of HEAD (dtf landed), make only the `tests/readopt.rs` changes. `--test readopt` is PRE passed
      and exactly 1 failed: the new test, on `!path.exists()`. The strengthened test passes: its line is HEAD's.
    - GREEN: `--test readopt` is PRE+1 passed, 0 failed. `--test stub_game` keeps PRE: its quit-kill test has an
      after script, so it takes `Owed`, and its funnel line is Task 2's. `--lib funnel::` and `--lib game::record`
      keep PRE.
  </behavior>
  <action>
    Measure PRE first. Run `--test readopt`, `--test stub_game`, `--test funnel`, `--test single_flight`,
    `--lib funnel::` and `--lib game::record`, and record the six passed counts in SUMMARY (expected 17, 15, dtf's,
    dtf's, 22 and 3).

    Then RED. Write the `tests/readopt.rs` changes from `<behavior>` and run `--test readopt`. Record in SUMMARY that
    exactly the new test fails, and on which assertion. Then change the three source files.

    `session.rs` (per D-31 and the todo's Idea):
    - Add `#[derive(Debug)] pub enum QuitKilledRecord`, next to `quit_killed_record`, with two variants:
      - `Owed(PathBuf, LaunchRecord)`: the record carries an after script. Rewrite it as `quitKilled` so the next
        start runs the script (D-31);
      - `OwesNothing(PathBuf)`: it carries none. Remove it, as `SessionGuard::finish` would (quick 261128-dth).
    - `quit_killed_record(&self, id, killed_at_ms)` now answers `Option<QuitKilledRecord>`. It still answers `None`
      when the session or its kept record is absent.
      - When the kept record's `after_script` is `None`, take the record out of the state (`state.record.take()`),
        so nothing rewrites it later and `owes_after_script` answers `false`, and answer
        `QuitKilledRecord::OwesNothing(path)`.
      - Otherwise mark it exactly as today (`state` `QuitKilled`, `killed_at_ms`) and answer
        `QuitKilledRecord::Owed(path, record.clone())`.
      - Rewrite its doc to say both.
    - Add `pub fn owes_after_script(&self, id: SessionId) -> bool` on `LaunchSessions`. It is true when the session is
      quit-killed and its kept record carries an after script.
      - Doc: whether the quit's kill left this session's record on disk as `quitKilled`, owing its after script to the
        next start (D-31). It is false before a kill, for a launch with no after script (its record was removed at
        the kill, quick 261128-dth), and for a record that was never written.
      - It answers the same before and after the quit hook runs, so a tail may read it as soon as `quit_killed()` is
        true.
    - Add `pub fn owes_after_script(&self) -> bool` on `SessionGuard`, delegating as `quit_killed()` does.
    - Rewrite three docs:
      - the module doc's last paragraph: only `finish` and the quit's kill of a launch that owes no after script
        delete the record (quick 261128-dth); a launch the shutdown token cancelled keeps it;
      - the `QuitHook` doc: record the play time, then rewrite or remove the record;
      - `SessionGuard::finish`'s doc: a quit-killed session's record belongs to the kill. It is kept as `quitKilled`
        when it owes an after script, and removed at the kill when it owes none.
    - Leave `take_path_to_remove`, `replace_members`, `quit_killed`, `SessionFacts` and dtc's field docs as they
      are.

    `record.rs`:
    - Import `QuitKilledRecord` from `crate::funnel::session`, beside `SessionId`.
    - `mark_quit_killed` keeps its name and signature (its two callers do not change). It matches the answer of
      `ctx.sessions.quit_killed_record(id, killed_at_ms)`:
      - `Owed(path, record)`: `write_atomic` as today, with the same `Launch record not updated ({word})` warning;
      - `OwesNothing(path)`: `remove_record(&path)`. On an error, warn
        `Launch record not removed ({word})` with `e.word()`. It is fixed text with no path. A record that will not
        go says `running` on disk, so the next start proves it gone and removes it with nothing recorded;
      - `None`: nothing.
    - Rewrite `mark_quit_killed`'s doc: the quit's kill ended the session's game at `killed_at_ms`. A record that owes
      an after script says `quitKilled` and when; one that owes none is removed, as `SessionGuard::finish` would
      (quick 261128-dth). It is one bounded file operation inside the exit budget.
    - Rewrite `RecordState`'s doc: `quitKilled` is written only when the quit's kill ended a launch whose record
      carries an after script, which is owed to the next start (D-31).
    - In the module doc's first paragraph, the record is deleted when the funnel ends the session normally, or when
      the quit's kill ends a launch that owes no after script (quick 261128-dth).

    `readopt.rs`:
    - In `watch`'s `if session.quit_killed() {` block, pick the `general` line from `session.owes_after_script()`:
      - true: the present `"{app_name} was ended by the quit; its after script is owed to the next start"`;
      - false: `"{app_name} was ended by the quit"`.
      Keep `Level::Info`, `log.close()`, the `done` emit and the `return`.
    - Rewrite the comment above it: play time was recorded at the kill. The kill's observer marked the record
      `quitKilled` when an after script is owed, or removed it when none is (quick 261128-dth).
    - Rewrite the module doc:
      - the exit-watch paragraph's last sentence: if the quit's kill ended the game, the kill's observer already
        recorded play time, and kept the record as `quitKilled` for the next start when an after script is owed, or
        removed it when none is; the tail only says which;
      - the `quitKilled` bullet: such a record is a launch the quit ended that owes its after script.
    - In `owed_script`, keep the `let Some(args) = record.after_script.clone() else` arm exactly as it is. Rewrite only
      its comment: a `quitKilled` record with no after script is one an earlier build wrote, since the kill now
      removes such a record itself (quick 261128-dth). It owes nothing, and its play time was recorded at the quit.
    - Do not touch the `record_session_playtime(` call (dtc's), `adopt`, `begin_session(..)` or the Stopped-script
      branch's `mark_quit_killed` call. Its record carries a script, so it takes `Owed` and is unchanged.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch` before the checks.

    If the new test fails on anything but the record assertion at RED, or on any assertion at GREEN, stop and report
    the assertion and the line it saw in SUMMARY. Do not loosen an assertion to make it pass.

    Commit once, staging only the four paths:
    - `git add` the four paths.
    - `git commit -m "fix(quick-261128-dth): a quit-killed re-adopted game that owes no after script has its record removed at the kill and is not logged as owed" -m "<body>" -- <the four paths>`.
    - The body has three bullets:
      - session/record: `quit_killed_record` answers `Owed` (rewritten as `quitKilled`, D-31) or `OwesNothing`
        (removed at the kill, one bounded file operation), and `owes_after_script` says which;
      - readopt: the quit-killed tail names an owed script only when one is owed. A record an earlier build left is
        still removed by the next start;
      - tests: the no-script quit-kill of an adopted game (record gone, play time once, the short line, the next
        start reads nothing), and the owed line pinned in the existing quit-kill test.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test readopt   # passed count, 0 failed [PRE=17 measured first EXPECT==PRE+1 GUARD MUTATION: answer Owed whatever the after_script (the new test fails on the record), or always write the owed line (the new test fails on the line), or never write it (the strengthened test fails)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test stub_game   # passed count, 0 failed: the funnel quit-kill test owes a script and takes Owed [PRE=15 EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib funnel::   # passed count, 0 failed [PRE=22 EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib game::record   # passed count, 0 failed [PRE=3 on this host EXPECT==PRE]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status; also proves every match on QuitKilledRecord is exhaustive [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/session.rs src-tauri/crates/gamelib-launch/src/game/record.rs | grep -c 'QuitKilledRecord::OwesNothing('   # code lines: session.rs builds it once, record.rs matches it once [HEAD=0 EXPECT==2 @a832fa684]</automated>
    <automated>awk '/pub fn mark_quit_killed/,/^}/' src-tauri/crates/gamelib-launch/src/game/record.rs | grep -v '^[[:space:]]*//' | grep -c 'remove_record('   # region-scoped to mark_quit_killed: the kill removes a record that owes nothing [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/session.rs | grep -c 'pub fn owes_after_script'   # LaunchSessions and SessionGuard [HEAD=0 EXPECT==2 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/game/readopt.rs | grep -c 'was ended by the quit'   # code lines: the owed line and the short line [HEAD=1 EXPECT==2 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/game/readopt.rs | grep -c 'session.owes_after_script()'   # the adopted tail picks its line [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>awk '/^fn owed_script/,/^}/' src-tauri/crates/gamelib-launch/src/game/readopt.rs | grep -c 'let Some(args) = record.after_script.clone() else'   # the arm that still clears a record an earlier build left [HEAD=1 EXPECT==1 @a832fa684]</automated>
    <automated>git diff --quiet HEAD -- src-tauri/crates/gamelib-launch/tests/fixtures && test -z "$(git ls-files --others --exclude-standard src-tauri/crates/gamelib-launch/tests/fixtures)"   # exit status: this item edits and adds no fixture [EXPECT==0]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/funnel/session.rs src-tauri/crates/gamelib-launch/src/game/record.rs src-tauri/crates/gamelib-launch/src/game/readopt.rs src-tauri/crates/gamelib-launch/tests/readopt.rs; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (four .rs files, no parser), so no npx prettier --check is written; cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @a832fa684 GUARD MUTATION: add src/frontend/state/libraryState.ts to the list]</automated>
  </verify>
  <done>
    - The quit's kill of a launch whose record carries no after script removes the record in the kill hook. One that
      carries a script is rewritten as `quitKilled`, as before.
    - The re-adopted game's tail writes `stubapp was ended by the quit` for the first and the present owed line for
      the second, each exactly once. Play time is recorded once at the kill, and the next start finds nothing.
    - `--test readopt` is PRE+1. `stub_game`, `--lib funnel::`, `--lib game::record`, clippy and rustfmt are
      unchanged, and no fixture moved.
    - PRE and RED (the one failing test and its assertion) are recorded in SUMMARY. One commit holds exactly the four
      paths.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The funnel's quit-killed tail names an owed after script only when one is owed</name>
  <files>src-tauri/crates/gamelib-launch/src/funnel/run.rs, src-tauri/crates/gamelib-launch/tests/stub_game.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs: in `lead`, the block from the `// D-31: the quit's kill ended this game.` comment through the end of `if session.quit_killed() { .. }`; `begin_session`'s doc comment (two lines above `pub(crate) fn begin_session`). Read the closure only to leave it alone (dtc's).
    - src-tauri/crates/gamelib-launch/tests/stub_game.rs: `Recorded` (lines 117-128), `funnel_params`, `funnel_ctx`, `funnel_ctx_with`, `stub_record_path`, `wait_for_record`, `game_pid` (871-947, as dtd left them), and 1133-1233 (`after_script_settings`, `last_played`, `ran_the_after_script`, `now_ms`, `quit_kill_through_the_funnel_records_playtime_and_owes_the_after_script`, the test to copy).
  </read_first>
  <behavior>
    The strengthened existing test `quit_kill_through_the_funnel_records_playtime_and_owes_the_after_script`:
    - Replace its last line check, the `any(|line| line.contains("was ended by the quit"))` assert. Now exactly one
      `recorded.general` line ends with `(stubapp) was ended by the quit; its after script is owed to the next start`.
      Everything else stays.

    New test `quit_kill_through_the_funnel_of_a_game_with_no_after_script_removes_its_record`, placed right after it:
    - Setup:
      - `FakeHome::new("stub-game-quitfunnel-noscript-")`;
      - `funnel_ctx_with(&home, &recorded, 60_000, serde_json::json!({ "verboseLogs": true }), false)`, with no
        `afterLaunchScriptPath`, so `launch_script_args` answers `None`;
      - `Strays`, and `path = stub_record_path(&home)`.
    - Run: spawn `run_launch` as the copied test does, wait for the game's pid and add it to `Strays`. Then
      `wait_for_record(&path).after_script.is_none()`: a game with no after script writes a record that owes none.
    - Kill: `t0`, `kill_all` is 1, `t1`. The funnel answers within `LIMIT` with an `Ok` status, and the game is no
      longer alive.
    - The record: `!path.exists()`, with a message saying a quit-kill that owes no after script removes the record at
      the kill.
    - The play time: `last_played(&home)` is `Some(s)` with `iso_string(t0) <= s <= iso_string(t1)`.
    - The tail: `!ran_the_after_script(&steps)`.
    - The line:
      - exactly one `recorded.general` line ends with `(stubapp) was ended by the quit`;
      - none contains `after script is owed`.
    - `ctx.flights.is_empty() && ctx.sessions.is_empty()`.

    RED and GREEN:
    - RED: at Task 1's code, make only the `tests/stub_game.rs` changes. `--test stub_game` is PRE passed and exactly
      1 failed: the new test, on its line assertion. The record is already gone through Task 1's shared kill hook. If
      it fails on the record assertion instead, stop: Task 1's mechanism did not reach the funnel's session. The
      strengthened test passes, since its line is HEAD's.
    - GREEN: `--test stub_game` is PRE+1 passed, 0 failed. `--test readopt` keeps Task 1's count, and `--test funnel`,
      `--test single_flight` and `--lib funnel::` keep PRE.
  </behavior>
  <action>
    RED first: write the `tests/stub_game.rs` changes from `<behavior>` and run `--test stub_game`. Record the one
    failing test and its assertion in SUMMARY. Then change `run.rs`.

    `run.rs`:
    - In `lead`'s `if session.quit_killed() {` block, pick the `general` line from `session.owes_after_script()`:
      - true: the present
        `"{title} ({app_name}) was ended by the quit; its after script is owed to the next start"`;
      - false: `"{title} ({app_name}) was ended by the quit"`.
      Keep `Prefix::Backend`, `Level::Info` and everything after the line: `log.close()`, `release_engine`,
      `release_display_sleep`, `recent_add`, the `done` status and the answer.
    - Rewrite the `// D-31:` comment above the block:
      - the quit's kill ended this game, and its play time was recorded at the kill;
      - when the game has an after script, its record says `quitKilled` and the script is owed to the next start;
      - when it has none, the kill removed the record, as `finish` would, and nothing is owed (quick 261128-dth);
      - nothing unbounded (a script, a network call) runs inside the exit budget. The rest of the tail is what is
        bounded and local.
    - Rewrite `begin_session`'s doc. It begins the launch's session (88.3-07): the facts its record carries, and the
      quit hook that records the play time at the kill. The hook then rewrites the record as `quitKilled` when it owes
      an after script, or removes it when it owes none (D-31, quick 261128-dth).
    - Change nothing else in `run.rs`. That includes the hook closure, its `record_session_playtime` call (dtc's) and
      its `record::mark_quit_killed` call. The siblings' tail edits and dtf's join notice stay.

    `tests/stub_game.rs`: the two changes in `<behavior>` only. Reuse `funnel_ctx_with`, `funnel_params`,
    `stub_record_path`, `wait_for_record`, `game_pid`, `last_played`, `ran_the_after_script`, `now_ms` and
    `iso_string`. Add no import unless the compiler asks for one.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch` before the checks.

    Commit once, staging only the two paths:
    - `git add` the two paths.
    - `git commit -m "fix(quick-261128-dth): the funnel's quit-kill tail names an owed after script only when one is owed" -m "<body>" -- <the two paths>`.
    - The body has two bullets:
      - funnel: the quit-killed branch logs `{title} ({app_name}) was ended by the quit` when the launch owes no
        after script. Its record was removed at the kill (the previous commit). The owed line is unchanged when a
        script is owed;
      - tests: the no-script quit-kill through the funnel (record gone, play time at the kill, the short line), and
        the owed line pinned in the existing funnel quit-kill test.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test stub_game   # passed count, 0 failed [PRE=Task 1's count EXPECT==PRE+1 GUARD MUTATION: always write the owed line in lead (the new test fails), or never write it (the strengthened test fails)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test readopt   # passed count, 0 failed [PRE=Task 1's count EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test funnel   # passed count, 0 failed: no recorded case drives the quit-kill [PRE measured in Task 1 EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight   # passed count, 0 failed [PRE measured in Task 1 EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib funnel::   # passed count, 0 failed [PRE=22 EXPECT==PRE]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -c 'was ended by the quit'   # code lines: the owed line and the short line [HEAD=1 EXPECT==2 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -c 'session.owes_after_script()'   # the funnel's tail picks its line [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -c 'record::mark_quit_killed(&ctx, id, killed_at)'   # the quit hook's call is untouched [HEAD=1 EXPECT==1 @a832fa684]</automated>
    <automated>git diff --quiet HEAD -- src-tauri/crates/gamelib-launch/tests/fixtures && test -z "$(git ls-files --others --exclude-standard src-tauri/crates/gamelib-launch/tests/fixtures)"   # exit status: this item edits and adds no fixture [EXPECT==0]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/funnel/run.rs src-tauri/crates/gamelib-launch/tests/stub_game.rs; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (two .rs files, no parser), so no npx prettier --check is written; cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @a832fa684 GUARD MUTATION: add src/frontend/state/libraryState.ts to the list]</automated>
  </verify>
  <done>
    - The funnel's quit-killed tail writes `{title} ({app_name}) was ended by the quit` for a launch that owes no
      after script, and the present owed line for one that does, each exactly once. Its record is gone in the first
      case and kept as `quitKilled` in the second.
    - `--test stub_game` is Task 1's count + 1. `readopt`, `funnel`, `single_flight`, `--lib funnel::`, clippy and
      rustfmt are unchanged, and no fixture moved.
    - RED (the one failing test and its assertion) is recorded in SUMMARY. One commit holds exactly the two paths.
  </done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with its Resolution, refresh the graph</name>
  <files>.planning/todos/completed/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md (39 lines)
    - .planning/todos/completed/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md, its `## Resolution` section only. That is dtf's, the sibling shape: a `## Resolution (quick <id>, <date>)` heading, then bold-lead paragraphs in plain prose.
  </read_first>
  <action>
    - Run `git mv .planning/todos/pending/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md .planning/todos/completed/`.
      Use `git mv`, not a copy and a delete.
    - Leave the frontmatter alone. `completed/` is exempt from the todo gate, and the three triage keys are already
      present.
    - Append `## Resolution (quick 261128-dth, 2026-11-28)`, in the plain prose of the sibling completed todos.
      Cover:
      - **Cause.**
        - The quit's kill hook (`record::mark_quit_killed` through `LaunchSessions::quit_killed_record`) rewrote
          every quit-killed record as `quitKilled`, whether or not it carried an after script.
        - Only `SessionGuard::finish` removes a record, and a quit-killed session never reaches it (88.3-07).
        - Both quit-killed tails wrote the owed line unconditionally: the re-adopted game's (`game/readopt.rs`) and
          the funnel's own (`funnel/run.rs`, which the todo asked to check and which had the same wording).
      - **Change.**
        - `quit_killed_record` answers `QuitKilledRecord::Owed` or `QuitKilledRecord::OwesNothing`.
          - `Owed` is a record that carries an after script. It is rewritten as `quitKilled`, so D-31's next-boot
            script still runs.
          - `OwesNothing` is a record with none. It is removed at the kill by `remove_record`: one bounded
            regular-file delete inside the 5 s exit budget, with no new task, timer or spawn.
        - `owes_after_script()` picks each tail's line. A launch that owes nothing logs
          `{app_name} was ended by the quit` (re-adopted) or `{title} ({app_name}) was ended by the quit` (funnel).
          One that owes a script keeps the present wording.
        - "Owed" is the record's own `afterScript`. A record written without its script (too large), or never
          written, makes no owed claim either, because the next start could not run a script it does not hold.
      - **Constraints kept.**
        - Play time is recorded once, at the kill, before the record is touched. The next start finds no record and
          records nothing: the new readopt test runs it and checks both stored values.
        - A record an earlier build left as `quitKilled` with no script (the one this todo found) is still removed by
          the next start's `owed_script` `None` arm, which is unchanged.
        - The new lines and the `Launch record not removed ({word})` warning carry no path, pid or captured text.
      - **Golden.** No recorded funnel case drives the quit-kill, so no delta and no fixture changed. The proof is
        the two new tests, one per path, and the owed line now pinned exactly in the two existing quit-kill tests.
      - **Verified.** The counts from Task 1 (`--test readopt` PRE+1, `stub_game`, `--lib funnel::`,
        `--lib game::record`, clippy and rustfmt clean) and from Task 2 (`--test stub_game` +1, the rest
        unchanged). Add the two commit shas.
    - Name no user path.
    - Run `graphify update .` (CLAUDE.md: after modifying code). `graphify-out/` is gitignored, so nothing from it is
      staged.
    - Commit only the rename:
      `git commit -m "docs(quick-261128-dth): close the quit-killed record with no after script kept and logged as owed todo" -m "<one line>" -- .planning/todos/pending/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md .planning/todos/completed/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md`.
      End the message with the Co-Authored-By trailer from the session's attribution reminder.
    - Leave PLAN, SUMMARY and STATE to the quick workflow's own docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md && test ! -e .planning/todos/pending/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md   # exit status [HEAD=1 EXPECT==0 @a832fa684]</automated>
    <automated>grep -c '^## Resolution (quick 261128-dth, 2026-11-28)$' .planning/todos/completed/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md   # the file is absent at HEAD [HEAD=error:2 EXPECT==1 @a832fa684]</automated>
    <automated>grep -c 'QuitKilledRecord\|owes_after_script\|remove_record\|owed_script' .planning/todos/completed/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md   # the Resolution names the answer, the line's decider, the removal and the earlier-build arm [HEAD=error:2 EXPECT>=4 @a832fa684]</automated>
    <automated>s=$(git log -1 --format=%s -- .planning/todos/completed/2026-11-28-quit-killed-record-with-no-after-script-is-kept-and-logged-as-owed.md) && printf '%s\n' "$s" | grep -c '^docs(quick-261128-dth)'   # the rename is committed; git's status is captured before the grep [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>pnpm -s planning-gates   # gates passed of 12; the todo gate covers pending/ only [HEAD=12 EXPECT==12 @a832fa684]</automated>
    Formatter: the only path written is under `.planning/` and is prettier-ignored (`{"ignored":true,"inferredParser":null}`, measured on the pending and the completed path), so no `npx prettier --check` is written. It would be a green that proves nothing.
  </verify>
  <done>
    - The todo is in `.planning/todos/completed/`, moved by `git mv` with its history kept.
    - Its Resolution records the cause, the change on both paths, the constraints kept, why no golden moved, and the
      verified counts with both commit shas.
    - The rename is committed alone. Planning gates pass 12 of 12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| kill hook -> launch record on disk | What the quit's kill leaves under `<appFolder>/launches/` for the next start to act on |
| launch record -> next start (re-adopt) | A record is only a claim; the next start proves it before it signals or runs anything |
| funnel / re-adopt -> `gamelib.log` | The quit-kill lines the user and the UAT read |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-dth-01 | Repudiation | `gamelib.log` claims an after script is owed that does not exist | low | mitigate | Both tails pick the line from `owes_after_script()`, which reads the kept record's own `afterScript`. The two new tests assert the short line and no owed line; the two existing tests assert the owed line exactly once |
| T-dth-02 | Tampering | the record removal follows a link or deletes the wrong file | medium | mitigate | `remove_record` is reused unchanged: a regular file only, the one computed path from `record_path`, nothing recursive, a missing file is fine |
| T-dth-03 | Denial of Service | removal work inside the 5 s exit budget | low | mitigate | One `symlink_metadata` and one `remove_file`, in the existing hook, in place of a `write_atomic`. No task, timer, spawn or wait is added |
| T-dth-04 | Tampering | an owed after script lost because its record was removed | medium | mitigate | `OwesNothing` is answered only when the kept record's `after_script` is `None`. A record with a script takes `Owed`, unchanged. `a_quit_killed_record_runs_its_after_script_at_boot_then_is_removed` and both existing quit-kill tests stay green |
| T-dth-05 | Tampering | a member refresh racing the kill rewrites a removed record as `running` | low | accept | Pre-existing, and the same race exists for today's rewrite. `replace_members` refuses once the session is quit-killed, and now also finds no kept record. A record that lands anyway says `running`; the next start proves the game gone and removes it with nothing signalled or recorded |
| T-dth-06 | Information Disclosure | the new log lines | low | mitigate | Fixed text with the app name (and the funnel's title), as the present lines; the removal warning carries only `RecordError::word()` |
| T-dth-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded, and `Cargo.lock` is untouched, so there is no legitimacy gate to run |
</threat_model>

<verification>
- Task 1's battery is green on this host:
  - `--test readopt` PRE+1 passed, and `stub_game`, `--lib funnel::` and `--lib game::record` at PRE;
  - clippy `-D warnings` and `cargo fmt --check` exit 0;
  - `QuitKilledRecord::OwesNothing(` is built once and matched once, and `mark_quit_killed` calls `remove_record`;
  - `readopt.rs` has both lines and picks between them with `session.owes_after_script()`, and `owed_script`'s
    `None` arm is intact;
  - no fixture is edited or added.
- Task 2's battery is green on this host:
  - `--test stub_game` is Task 1's count + 1, and `readopt`, `funnel`, `single_flight` and `--lib funnel::` are
    unchanged;
  - `run.rs` has both lines and picks between them with `session.owes_after_script()`, and the quit hook's call is
    untouched.
- PRE and RED were observed before each implementation and are recorded in SUMMARY.
- Task 3's battery: the todo has moved and holds its Resolution, the rename is committed, and the planning gates pass
  12 of 12.
- Nothing is owed to CI alone.
</verification>

<success_criteria>
- A quit-killed launch with no after script leaves no record on disk and logs `... was ended by the quit` with no
  owed claim, on both the re-adopted and the funnel path.
- A quit-killed launch with an after script still leaves its `quitKilled` record and logs the present owed line
  (D-31).
- Play time is recorded once, at the kill. The next start records nothing for a removed record, and still clears a
  record an earlier build left.
- No golden fixture changes. The todo is in `.planning/todos/completed/` with a Resolution section.
</success_criteria>

<output>
Create `.planning/quick/261128-dth-fix-the-todo-at-planning-todos-pending-2026-11-28-quit-kille/261128-dth-SUMMARY.md` when done.
</output>
