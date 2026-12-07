---
phase: quick-261128-dtc
plan: 01
type: execute
wave: 6
depends_on:
  - "261128-dt7"
  - "261128-dt8"
  - "261128-dt9"
  - "261128-dta"
  - "261128-dtb"
files_modified:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
  - src-tauri/crates/gamelib-launch/src/funnel/session.rs
  - src-tauri/crates/gamelib-launch/src/game/readopt.rs
  - src-tauri/crates/gamelib-launch/tests/funnel.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
  - .planning/todos/pending/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md
  - .planning/todos/completed/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md
files_deleted:
  - .planning/todos/pending/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md
autonomous: true
requirements:
  - "quick:261128-dtc"

must_haves:
  truths:
    - "When the save download, the engine step and the before script take 20 s, 10 s and 60 s of wall time and the game runs 90 s, `funnel--pairwise-05`'s stored `gog-app.totalPlayed` grows by the game's 90 s alone: the same value the untimed golden records after the deltas. `gog-app.lastPlayed` is the game's end (`2026-01-01T00:03:00.000Z`), and every other event is the golden's, event for event. At HEAD the total grows by 180 s"
    - "A GOG playtime post counts from the launch hook too. With the same timing and playtime sync on, the `updateGOGPlaytime` hook event's args are exactly `[\"2026-01-01T00:01:30.000Z\", \"2026-01-01T00:03:00.000Z\"]`, the 90 s the game ran. The GOG manager posts `floor((end - start) / 60 s)` minutes, and `usePlayTime` adopts the server total when it is larger than the local one. So a post counted from the Play press would put the pre-launch time back into the local total"
    - "A game ended by the quit's kill and a re-adopted game count from the same instant. `record_session_playtime` takes only the launch hook's instant (`start_playing_at_ms`), for `lastPlayed`/`totalPlayed` and for runs-for-me alike. Neither caller (the funnel's quit hook, `readopt.rs`) passes the Play's instant to it"
    - "`firstPlayed` still takes the Play's instant at its recorded place: it is a date, not a duration. The runs-for-me signal is unchanged (already from the launch hook, quick 261029-mkz). `SessionFacts` and `LaunchRecord` keep their `launch_started_at_ms` field (the on-disk record), but nothing counts play time from it"
    - "The stored total rounds to the nearest minute: the stored total plus the session's minutes, rounded half up instead of floored, and still a whole number of minutes. On an empty store a session of 29 s adds 0, 30 s adds 1, 89 s adds 1, 90 s adds 2 and 150 s adds 3"
    - "The 59 `golden/funnel` cases still replay inside `golden_funnel_compared_at_its_floor`. The rounding is the documented delta `total-played-rounds-to-the-nearest-minute`. It first checks that each recorded `totalPlayed` is the TS floor for its case's own `tsStore` and `sessionMs`, then compares the rounded value: it applies to the 46 cases with a 90 s session and leaves the 5 s case alone. The start move needs no delta, because the replay's clock moves only inside the launch hook. No recorded `expected/`, `cases.json` or `MANIFEST.json` byte changes. `single_flight` (its five play-time goldens record 0), `readopt` and `stub_game` keep their counts"
    - "The todo has moved from `.planning/todos/pending/` to `.planning/todos/completed/` by `git mv`, and gained a `## Resolution (quick 261128-dtc, 2026-11-28)` section"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      provides: "The tail's `record_session_end` and the GOG post count from `launched_at_ms`. The quit hook in `begin_session` calls `record_session_playtime` with the launch hook's instant only. The Play's instant is renamed `launch_started_at_ms` and feeds only `firstPlayed` and the session facts. Both comments on the two instants and the module doc's play-time wording are rewritten"
      contains: "record_session_end(ctx, &app_name, launched_at_ms, finished_ms)"
    - path: src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
      provides: "`record_session_playtime` without the Play-press parameter. `record_session_end` rounds the session to the nearest minute. The module doc and both function docs are rewritten"
      contains: "(session_minutes + stored_total).round()"
    - path: src-tauri/crates/gamelib-launch/src/funnel/session.rs
      provides: "The two `SessionFacts` field docs: the Play's instant (`firstPlayed`, the record) and the launch hook's instant (every play-time write)"
      contains: "quick 261128-dtc"
    - path: src-tauri/crates/gamelib-launch/src/game/readopt.rs
      provides: "A re-adopted game records its play time from `record.start_playing_at_ms` alone"
      contains: "record.start_playing_at_ms"
    - path: src-tauri/crates/gamelib-launch/tests/funnel.rs
      provides: "The `preLaunchMs` timing seam (`timed_tape`, used by `replay_with`), the `totalPlayed` reshape in `expected_events`, the module-doc bullet and paragraph, and three tests: `the_played_time_counts_from_the_launch_hook_not_from_the_pre_launch_work`, `the_gog_playtime_post_counts_from_the_launch_hook`, `the_stored_total_rounds_the_session_to_the_nearest_minute`"
      contains: "the_played_time_counts_from_the_launch_hook_not_from_the_pre_launch_work"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
      provides: "The `total-played-rounds-to-the-nearest-minute` delta: why the replay compares the rounded `totalPlayed`, and why the new start needs no delta"
      contains: "total-played-rounds-to-the-nearest-minute"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      to: src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
      via: "lead: launched_at_ms (taken right before hooks.launch) -> play_times.record_session_end(ctx, &app_name, launched_at_ms, finished_ms) -> tsStore lastPlayed, totalPlayed; and hooks.update_gog_playtime(&app_name, &iso_string(launched_at_ms), &iso_string(finished_ms))"
      pattern: "launched_at_ms, finished_ms"
    - from: src-tauri/crates/gamelib-launch/src/game/readopt.rs
      to: src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
      via: "the funnel's quit hook (begin_session) and the re-adopted game's end -> record_session_playtime(ctx, runner, app_name, start_playing_at_ms, ended_ms) -> record_session_end from the launch hook's instant"
      pattern: "record_session_playtime\\("
    - from: src-tauri/crates/gamelib-launch/tests/funnel.rs
      to: src-tauri/crates/gamelib-launch/tests/common/funnel_rig.rs
      via: "replay_with hands RecordingHooks and RecordingSteps timed_tape(&rig, scenario.preLaunchMs), which moves rig.clock on the download's syncSaves, the engine_launch_select and the before script events; absent key = rig.tape itself"
      pattern: "preLaunchMs"
    - from: src-tauri/crates/gamelib-launch/tests/funnel.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
      via: "expected_events notes `total-played-rounds-to-the-nearest-minute` when it rewrites a recorded totalPlayed; golden_funnel_compared_at_its_floor requires every applied delta documented and every documented delta applied"
      pattern: "total-played-rounds-to-the-nearest-minute"
---

<objective>
A game's played time counts from the launch hook, where the runs-for-me signal already counts from. It no longer
counts from the Play press, before the save download, the engine step and the before script. This holds on every
path that writes play time: the funnel's tail, the GOG playtime post, a game the quit's kill ended and a re-adopted
game. The stored total then rounds the session to the nearest minute instead of flooring it. Then close the todo.

What the code does today (measured at `a832fa684`). dt7 to dtb will have shifted the line numbers, so find each spot
by its text.
- `src-tauri/crates/gamelib-launch/src/funnel/run.rs`:
  - `lead` reads `start_ms` at 356, under the comment ``startPlayingDate`, taken before any pre-launch work``. It
    feeds four places:
    - `first_played_if_new` (358);
    - `begin_session`'s `launch_started_at_ms` (605);
    - `record_session_end(.., start_ms, finished_ms)` (733);
    - the GOG post's first instant (745).
  - `launched_at_ms` is read at 592, right before the launch hook. It feeds only `begin_session`'s
    `start_playing_at_ms` and the runs-for-me elapsed (715).
  - The quit hook in `begin_session` (825-840) calls `record_session_playtime` with both instants.
- `src-tauri/crates/gamelib-launch/src/funnel/playtime.rs`:
  - `record_session_end` (111-132) writes `lastPlayed`, then `(session_minutes + stored_total)` floored as
    `totalPlayed`.
  - `record_session_playtime` (139-158) counts the totals from `launch_started_at_ms` and runs-for-me from
    `start_playing_at_ms`. Its callers are `run.rs`'s quit hook and `src/game/readopt.rs:472` (the re-adopted
    game's end).
  - The module doc (5-8) records both the early start and the floor as copied from the TS.
- `src/funnel/session.rs:41` documents `launch_started_at_ms` as "`startPlayingDate` of the funnel".
- `launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`), so the todo's first `files:` path has no TS side to change.

Why no golden records the early start (measured):
- `tests/common/funnel_rig.rs` pins `FakeClock` at `2026-01-01T00:00:00.000Z`. Only `replay_with`'s `with_on_launch`
  moves it, by `sessionMs`, inside the launch hook. So `start_ms == launched_at_ms` in every recorded case.
- Moving the start therefore changes no golden. A test has to give the pre-launch work wall time. The plan adds a
  test-only `preLaunchMs` key to the in-memory scenario (never in `cases.json`). `replay_with` reads it through
  `timed_tape`, a wrapper around the tape it already hands the hooks and steps. The wrapper moves `rig.clock` when
  the download's `syncSaves` hook event, the `engine_launch_select` event or the before `script` event is taped.
  With the key absent, the hooks and steps get `rig.tape` itself, so dt7's tests and every golden replay
  byte-identically.
- `funnel--pairwise-05` is the base:
  - GOG `gog-app`, linux, native, online, `autoSyncSaves: true`, a before script, `launch.resolves: true`,
    `tsStore {hasApp: true, totalPlayed: 120}`, `sessionMs: 90000`, `disablePlaytimeSync: true`;
  - its recorded tail writes `gog-app.lastPlayed 2026-01-01T00:01:30.000Z`, then `gog-app.totalPlayed 121`;
  - with `pairwise-02`, it is one of only two goldens that have all three pre-launch works and reach the tail, and
    `pairwise-02` answers `launched: false`;
  - it is linux, so no runs-for-me event (an instant of its own) appears;
  - dta flips its `disablePlaytimeSync` in memory to reach the post, and this plan does the same for the GOG test.

The rounding decision (the todo asks for one; Claude's discretion, recorded here):
- Round, half up: `(session_minutes + stored_total).round()`.
  - The stored total is a whole number, so this adds the session rounded.
  - Rust's `f64::round` (half away from zero) is `Math.round` for every non-negative total.
- Why not keep the floor? Every session loses its fraction of a minute, about 30 s on average. A session under a
  minute adds nothing, however many there are. The early start hid part of that loss; moving the start to the launch
  hook exposes it.
- Why not store fractional minutes? The store is read as whole minutes:
  - the renderer's `splitDuration` (`src/frontend/screens/Game/GamePage/playTimeSummary.ts`);
  - `usePlayTime`'s comparison with the GOG server's whole-minute total (`usePlayTime.ts` 37-40).
  A fractional total would change that format for every reader.
- The GOG manager's own `Math.floor` of the posted minutes (`src/backend/storeManagers/gog/games.ts` 1697-1705) is
  not changed. It is the server's count, TS-side, and outside this todo. A local total that rounds is never below
  the server's floored total for the same sessions, so `usePlayTime`'s adopt-the-larger rule never undoes it.

Golden facts for the rounding (measured at `a832fa684`):
- 47 of the 59 `golden/funnel` cases record a `tsStore` `<app>.totalPlayed` set:
  - 46 with `sessionMs: 90000`, recording `floor(0 + 1.5) = 1` or `floor(120 + 1.5) = 121`. They round to 2 and 122;
  - one, `funnel--short-session-leaves-runs-for-me-alone`, with `sessionMs: 5000`, recording 0, which stays 0;
  - the two `playAgain` cases record it twice, each from the reseeded total.
- `golden/single_flight`: 5 of its 24 cases record a `totalPlayed`, all 0, under the same pinned clock with no
  session. So it needs no reshape, and its `deltas.json` stays `{}`.
- `tests/readopt.rs` and `tests/stub_game.rs` check `totalPlayed` only for presence or a number.

Built on dt7 to dtb (all run first, on the same files):
- From dt7: `case_named(id)`, and `replay_with`, whose body this plan gives the timed tape.
- From dt9: the borrowed tails, which `expected_events(FULL_TAIL_CASE)` reaches, so their `totalPlayed` comes
  reshaped by the sibling's own scenario.
- From dta: the GOG post's match; the post's start instant changes in place.
- From dtb: the final drop pass. This plan's reshape runs per event inside the first `filter_map`, before every
  borrowing reshape, so nothing is reshaped twice.
- This plan redefines nothing of theirs.

Sibling items after this one (dtd to dth) edit `lead` and the quit-killed branch. This plan touches only the two
instants, the tail's play-time write, the GOG post's start argument and the quit hook's call.

Purpose: a game's play time is the time it ran. It no longer includes the cloud-saves download, the engine step and
the before script, and a 90 s session no longer stores as 1 minute.
Output: the start moved on every play-time path, with the timing seam and two tests (commit 1). The rounding with
its golden delta and one test (commit 2). Then the todo is closed (commit 3).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md
@.planning/quick/261128-dt7-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-win/261128-dt7-PLAN.md
@.planning/quick/261128-dta-fix-the-todo-at-planning-todos-pending-2026-11-28-rejected-g/261128-dta-PLAN.md
@.planning/quick/261128-dtb-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-sen/261128-dtb-PLAN.md
@src-tauri/crates/gamelib-launch/src/funnel/run.rs
@src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
@src-tauri/crates/gamelib-launch/tests/funnel.rs

Host and tree facts (encode, do not rediscover):
- Windows host, Git Bash, sequential on `main`, no worktree. dt7, dt8, dt9, dta and dtb have landed before this
  runs. dtd to dth follow on this checkout, and another session may commit at the same time.
- The tree holds unrelated untracked files (`.planning/debug/*`, `.planning/quick-batches/`, other quick dirs,
  another pending todo). Stage and commit explicit paths only. Never `git add -A`, `git add .` or `git commit -a`.
  Commit with the paths as a pathspec (`git commit -m ... -- <paths>`).
- Never `git checkout -- <file>`: the husky post-checkout hook runs `pnpm i`. To revert a file use
  `git show HEAD:<path> > <path>`.
- `python3` on this host is the Microsoft Store stub. Use `python -I` (or `node -e`).
- `tests/funnel.rs`, `tests/single_flight.rs`, `tests/readopt.rs` (17 tests here) and `tests/stub_game.rs` (15 here,
  `force_quit_survival_then_re_adopt` among them) run on this host. Nothing in this plan is owed to CI alone.
- Rust shutdown contract: no new spawn, task, timer or exit work. Task 1 moves which instant feeds a write; Task 2
  swaps one rounding call. The timing seam is test code over the fake clock.

Measured at `a832fa684` (before dt7):
- `--test funnel` 5 passed, `--lib funnel::` 22, `--test single_flight` 13, `--test readopt` 17,
  `--test stub_game` 15.
- clippy (`+1.99.1`, `-D warnings`) exit 0, `cargo fmt --check` exit 0, `pnpm -s planning-gates` 12/12.
- Expected `--test funnel` counts once each sibling lands: dt7 8, dt8 9, dt9 10, dta 12, dtb 13. None of them changes
  `single_flight`'s 13. Golden `deltas.json` holds 11 keys after dtb.
- Measure the counts again before editing (PRE below) and record them in SUMMARY.

Prettier facts (`npx prettier --file-info`, measured at `a832fa684` for this plan):
- `run.rs`, `playtime.rs`, `session.rs`, `readopt.rs` and `tests/funnel.rs` report
  `{"ignored":false,"inferredParser":null}`. There is no parser for `.rs`, and `--check` would exit 2.
- `golden/funnel/deltas.json`, the pending todo path and the completed todo path report
  `{"ignored":true,"inferredParser":null}`.
- So no `npx prettier --check` is written into these verify blocks: it would fail, or be a green that proves nothing.
  `cargo fmt --check` is the `.rs` formatter check, and a `--file-info` loop proves the claim.

Source coverage:

| Source | Item | Covered by |
|--------|------|------------|
| GOAL (todo Problem) | The play-time start is taken before the cloud-saves download, the engine step and the before script, so `totalPlayed` includes them | Task 1 (the tail counts from `launched_at_ms`; the timed pairwise-05 test gives each of the three wall time) |
| GOAL (todo Problem) | `Math.floor` truncates 90 s to 1 min | Task 2 (round; 46 goldens move from 1 to 2 or from 121 to 122 under one delta) |
| GOAL (todo Problem) | Runs-for-me already uses the launch-hook clock | Task 1 (the same `launched_at_ms` now feeds every play-time write; runs-for-me unchanged) |
| GOAL (todo Problem) | Copied in `funnel/run.rs` (`start_ms`) and `funnel/playtime.rs` | Task 1 (both, plus the quit-kill and re-adopt callers of `record_session_playtime`, and `session.rs`'s field doc) |
| GOAL (todo Fix) | Take the play-time start right at the launch hook | Task 1 |
| GOAL (todo Fix) | Decide whether the stored total should round rather than floor | Task 2 (round, half up; keep-floor and fractional minutes rejected, see objective) |
| GOAL (todo `files:`) | `src/backend/launcher.ts` | Task 3 Resolution: deleted in `6a42fbb6e`; the GOG manager's own floor of posted minutes stays, see objective |
| GOAL (todo `found_by`) | `funnel--native-legendary-plain`, `funnel--saves-download-rejects-logs-and-goes-on` | Task 2 (both record `totalPlayed` 1, reshaped to 2; the tracer is the rounding test's base) |
| CONTEXT (discretion) | The GOG post's session is played time too | Task 1 (`the_gog_playtime_post_counts_from_the_launch_hook`) |
| CONTEXT (discretion) | `firstPlayed` | Task 1 keeps it at the Play's instant and place (a date, not a duration) |
| CONTEXT (planner brief) | Golden-delta convention, reuse earlier helpers | Task 2 (new delta, no recorded file edited); Task 1 reuses `case_named` and `replay_with` |
| CONTEXT (planner brief) | Move the todo to `completed/` | Task 3 (`git mv` plus `## Resolution`) |
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The play time counts from the launch hook, in the tail, the GOG post, the quit-kill and the re-adopted game</name>
  <files>src-tauri/crates/gamelib-launch/src/funnel/run.rs, src-tauri/crates/gamelib-launch/src/funnel/playtime.rs, src-tauri/crates/gamelib-launch/src/funnel/session.rs, src-tauri/crates/gamelib-launch/src/game/readopt.rs, src-tauri/crates/gamelib-launch/tests/funnel.rs</files>
  <precondition>dtb has landed: `grep -c 'save-upload-sends-no-first-done' src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json` is 1 and `grep -cE 'fn (case_named|replay_with)\(' src-tauri/crates/gamelib-launch/tests/funnel.rs` is 2; halt if not.</precondition>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs:
      - the module doc's first paragraph (the play-time item of its list);
      - in `lead`, the Play's instant under the `startPlayingDate` comment and its `first_played_if_new` call;
      - `launched_at_ms` and its comment (quick 261029-mkz), and the `begin_session(..)` call after it;
      - the tail from the runs-for-me record through the GOG block (as dta left it);
      - `begin_session` and its quit hook.
    - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs: the module doc (lines 1-18), `record_session_end`, `record_session_playtime`.
    - src-tauri/crates/gamelib-launch/src/funnel/session.rs lines 36-48 (`SessionFacts`).
    - src-tauri/crates/gamelib-launch/src/game/readopt.rs: the `record_session_playtime(` call (near line 472 at `a832fa684`).
    - src-tauri/crates/gamelib-launch/tests/common/funnel_rig.rs lines 30-50 (`PINNED_NOW_MS`, `FakeClock`) and 126-169 (`FunnelRig`, its `tape` and `clock`), plus the import of the `Tape` type at the top. Read only.
    - src-tauri/crates/gamelib-launch/tests/funnel.rs:
      - the module doc, with the siblings' bullets and dt7's non-golden paragraph;
      - `replay` and dt7's `replay_with` (where the hooks and the steps get `rig.tape.clone()`);
      - `expected_events`, `first_difference`, dt7's `case_named`;
      - dta's `a_rejected_gog_playtime_post_still_uploads_the_saves` (the in-memory scenario edit to copy).
    - The golden files, read only: `expected/funnel--pairwise-05/{events,result}.json` and the case in `cases.json`.
  </read_first>
  <behavior>
    The seam in `tests/funnel.rs`:
    - `preLaunchMs` is an optional object in a case's in-memory scenario, never in `cases.json`. Its keys are
      `savesDownload`, `engineStep` and `beforeScript`, each a number of ms; a missing key costs 0.
    - When `replay_with` builds the hooks and the steps, it gives both `timed_tape(&rig, s.get("preLaunchMs"))`.
    - With the key absent, `timed_tape` answers `rig.tape.clone()` itself.
    - With it present, it answers a `Tape` that forwards each event to `rig.tape`, then adds the event's cost to
      `rig.clock` (`fetch_add`, `SeqCst`). The costs:
      - `savesDownload`: a `hook` event whose `hook` is `syncSaves` and whose `args[0]` is `--skip-upload` (the
        download; the upload after the game costs nothing);
      - `engineStep`: a `rust` event on channel `engine_launch_select`;
      - `beforeScript`: a `script` event with `when: before`.

    New test `the_played_time_counts_from_the_launch_hook_not_from_the_pre_launch_work`:
    - Setup: `base = "funnel--pairwise-05"`, `case = case_named(base)`.
    - Guard: the scenario has
      - `runner` `gog`, `online` true and `gameSettings.autoSyncSaves` true;
      - `scripts.before.resolves` true and `hooks.launch.resolves` true;
      - `tsStore` `{hasApp: true, totalPlayed: 120}`, `sessionMs` 90000 and `globalSettings.disablePlaytimeSync`
        true.
      Each message names the key.
    - Script the timing: set `scenario.preLaunchMs` to
      `{"savesDownload": 20000, "engineStep": 10000, "beforeScript": 60000}` (90 s before the launch hook, as long
      as the game).
    - Expected and replay: `want = expected_events(base, &used)`, then `got = replay(&case, &used)`.
    - The timed want: `want_timed` is `want` with the one `tsStore` `gog-app.lastPlayed` value changed.
      - Before the change, assert the value is `2026-01-01T00:01:30.000Z`.
      - Set it to `2026-01-01T00:03:00.000Z`, the game's end after 90 s of pre-launch work.
    - Whole transcript: `first_difference(&got.events, &want_timed)` is `None`, and the panic message carries the
      difference.
    - For the reader: the `tsStore` `gog-app.totalPlayed` event of `got` equals `want`'s, the session alone. Read it
      from `want`, never hard-code it: Task 2 changes its value through the delta.
    - Plays: `got.plays` equals exactly `[{"status": "done"}]`.
    - At HEAD this fails: the tail counts from the Play, so `got`'s total is `floor(120 + 3.0) = 123`.

    New test `the_gog_playtime_post_counts_from_the_launch_hook`:
    - Setup: the same base, guard and `preLaunchMs`, plus `scenario.globalSettings.disablePlaytimeSync` set to
      `false`. The scenario's `hooks.updateGOGPlaytime` is `{resolves: null}`, so the post succeeds.
    - Replay: `got = replay(&case, &used)`.
    - Post: exactly one `hook` event has `hook` `updateGOGPlaytime`. Its `args` equal
      `["2026-01-01T00:01:30.000Z", "2026-01-01T00:03:00.000Z"]`: the launch hook's instant and the end, 90 s.
    - Plays: `got.plays` equals exactly `[{"status": "done"}]`.
    - At HEAD this fails: the first instant is `2026-01-01T00:00:00.000Z`.

    Guards that stay green:
    - `golden_funnel_compared_at_its_floor` compares 59 cases with no new delta. The seam is a no-op without the
      key, and the recorded clock never moves before the launch hook.
    - `--test readopt` and `--test stub_game` keep their PRE counts: the re-adopted game and the quit-kill take the
      new `record_session_playtime`.

    RED and GREEN:
    - RED: at the code of HEAD (dtb landed), add only the seam and the two tests. Exactly the two new tests fail,
      and every other test of `--test funnel` passes.
    - GREEN: `--test funnel` is PRE + 2 passed, 0 failed. `--lib funnel::`, `--test single_flight`,
      `--test readopt` and `--test stub_game` keep their PRE counts.
  </behavior>
  <action>
    Measure PRE first. Run `--test funnel`, `--lib funnel::`, `--test single_flight`, `--test readopt` and
    `--test stub_game`, and record the five passed counts in SUMMARY (expected 13, 22, 13, 17 and 15 after dtb).

    Then RED. Write the `tests/funnel.rs` changes below and run `--test funnel`. Record in SUMMARY that exactly the
    two new tests fail and the rest pass. Then change the four source files.

    `tests/funnel.rs`:
    - Add `fn timed_tape(rig: &FunnelRig, costs: Option<&Value>) -> Tape` and a small `fn pre_launch_cost(costs:
      &Value, event: &Value) -> u64`, as `<behavior>` says. Import `Tape` the way `tests/common/funnel_rig.rs`
      does.
    - In dt7's `replay_with`, bind `let tape = timed_tape(&rig, s.get("preLaunchMs"));` right after
      `rig.listen_to_play_time();`. Then pass `tape.clone()` to `RecordingHooks::with_tape` and
      `RecordingSteps::with_tape` in place of `rig.tape.clone()`.
      - The shell, the log sink and the emitter stay on `rig.tape`.
      - Change nothing else in `replay_with` or `replay`. With the key absent this is `rig.tape` itself, so every
        caller replays as before.
    - Add a doc line on `replay_with`: `preLaunchMs` is never in `cases.json`. A test adds it in memory to give the
      save download, the engine step and the before script wall time on the fake clock, which the TS recorder's
      clock never had (quick 261128-dtc).
    - Add the two `#[test]`s as `<behavior>` says. Use `case_named`, `replay`, `expected_events` and
      `first_difference`. The two instants are literals in the test, so write them as such and do not compute
      them through `iso_string`.
    - Add one sentence to the module doc's paragraph on non-golden tests (dt7's, extended by dta). Two tests give
      the pre-launch work wall time through `preLaunchMs` over `funnel--pairwise-05`: one shows the play time
      counts from the launch hook, the other that the GOG post does too. Both compare against that golden.
    - Do not change `FUNNEL_FLOOR`, `expected_events` (Task 2 changes it), `expected_plays`, `compare`,
      `got_plays`, or any sibling helper or test.

    `run.rs`:
    - In `lead`, rename the Play's instant, the one read under the `startPlayingDate` comment, to
      `launch_started_at_ms`. It now feeds only `first_played_if_new` and `begin_session`'s first instant, both
      unchanged in place and value.
    - Rewrite the comment above it. This is the instant of the Play, before any pre-launch work. `firstPlayed` (a
      date) and the launch record carry it. The play time counts from the launch hook's instant (quick
      261128-dtc), where the TS counted from here, so a session included the save download, the engine step and
      the before script.
    - Rewrite the comment above `launched_at_ms`. It is taken right at the launch hook. It is what the play signal
      (runs-for-me, quick 261029-mkz) and every play-time write (`lastPlayed`, `totalPlayed`, the GOG post, quick
      261128-dtc) count from: the time the game ran.
    - In the tail:
      - the session-end write becomes `play_times.record_session_end(ctx, &app_name, launched_at_ms, finished_ms);`;
      - the GOG post's first instant becomes `&iso_string(launched_at_ms)`, inside dta's match, which is otherwise
        unchanged;
      - nothing else in the tail moves.
    - In `begin_session`'s quit hook, call
      `record_session_playtime(&ctx, runner, &app_name, start_playing_at_ms, killed_at)`. Rewrite its comment: the
      launch hook's instant, as the tail counts from it (quick 261128-dtc).
      - `begin_session` keeps both parameters, and `SessionFacts` still gets both: the record carries the Play's
        instant.
    - In the module doc's first paragraph, the list item on the play time says it is counted from the launch hook
      (quick 261128-dtc). Change only those words. dtb's cloud-saves wording and the rejection paragraph stay as the
      siblings left them.

    `playtime.rs`:
    - `record_session_playtime` drops its Play-press parameter. Its parameters become
      `ctx, runner, app_name, start_playing_at_ms, ended_ms`.
      - Its body passes `start_playing_at_ms` to `record_session_end`, and keeps the runs-for-me elapsed from the
        same instant.
      - Rewrite its doc: `lastPlayed` and `totalPlayed`, then (but for Steam) the macOS runs-for-me record, all
        from the launch hook's instant, as the funnel's tail writes them (quick 261128-dtc).
    - `record_session_end`'s doc says `started_ms` is the launch hook's instant (quick 261128-dtc). Leave its
      arithmetic to Task 2.
    - In the module doc's **Play time** sentence, replace the clause on where the session starts. The play time
      counts from the launch hook, as runs-for-me does (quick 261128-dtc). The TS took `startPlayingDate` before any
      pre-launch work, so its session included the save download, the engine step and the before script. Leave the
      whole-minutes clause to Task 2.

    `session.rs`: rewrite the two `SessionFacts` field docs.
    - `launch_started_at_ms`: the instant of the Play, taken before any pre-launch work. `firstPlayed` and the
      record carry it, and no play time counts from it (quick 261128-dtc).
    - `start_playing_at_ms`: taken right at the launch hook's call. It is the time the game ran from, and what
      every play-time write counts from.

    `readopt.rs`: in the `record_session_playtime(` call at the re-adopted game's end, drop
    `record.launch_started_at_ms,`. Leave the `begin_session(..)` call and the record untouched.

    Do not remove the record's `launch_started_at_ms` field from `SessionFacts` or `LaunchRecord`. The on-disk
    record is read back by `readopt.rs`, including records an earlier build wrote.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch` before the checks.

    If the timed replay differs from `want_timed` on any event other than the two play-time writes, stop and report
    the event in SUMMARY. Do not widen the expected change to make it pass.

    Commit once, staging only the five paths:
    - `git add` the five paths.
    - `git commit -m "fix(quick-261128-dtc): the play time counts from the launch hook, not from before the save download, the engine step and the before script" -m "<body>" -- <the five paths>`.
    - The body has three bullets:
      - funnel: the tail's `lastPlayed`/`totalPlayed` and the GOG post count from the launch hook's instant, and
        `firstPlayed` keeps the Play's instant;
      - quit-kill and re-adopt: `record_session_playtime` takes only the launch hook's instant;
      - tests: the `preLaunchMs` timing seam, and two tests over `funnel--pairwise-05`. No golden changes: the
        recorded clock never moved before the launch hook.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test funnel   # passed count, 0 failed [PRE=13 after dtb, measured first EXPECT==PRE+2 GUARD MUTATION: pass the Play's instant back to record_session_end (the_played_time_counts_from_the_launch_hook_not_from_the_pre_launch_work fails)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib funnel::   # passed count, 0 failed [PRE=22 EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight   # passed count, 0 failed [PRE=13 EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test readopt   # passed count, 0 failed: the re-adopted game's new record_session_playtime call [HEAD=17 EXPECT==17 @a832fa684]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test stub_game   # passed count, 0 failed: force_quit_survival_then_re_adopt and the stub-game play-time writes [HEAD=15 EXPECT==15 @a832fa684]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status; also proves no caller still passes the dropped parameter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -cw 'start_ms'   # code lines still reading the old Play-press name; the renamed launch_started_at_ms is a different word [HEAD=5 EXPECT==0 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -c 'record_session_end(ctx, &app_name, launched_at_ms, finished_ms)'   # the tail's play-time write counts from the launch hook [HEAD=0 EXPECT==1 @a832fa684 GUARD MUTATION: pass launch_started_at_ms instead]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -c 'iso_string(launched_at_ms)'   # the GOG post's first instant [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <!-- planner-discipline-allow: launch_started_at_ms -->
    <automated>awk '/record_session_playtime\(/{p=1} p{print} p && /\);|\) *\{/{p=0}' src-tauri/crates/gamelib-launch/src/funnel/playtime.rs src-tauri/crates/gamelib-launch/src/funnel/run.rs src-tauri/crates/gamelib-launch/src/game/readopt.rs | grep -v '^[[:space:]]*//' | grep -c 'launch_started_at_ms'   # region-scoped: the definition's parameter list and the two calls' argument lists no longer carry the Play's instant (the field and begin_session keep it, legitimately) [HEAD=3 EXPECT==0 @a832fa684]</automated>
    <automated>awk '/record_session_playtime\(/{p=1} p{print} p && /\);|\) *\{/{p=0}' src-tauri/crates/gamelib-launch/src/funnel/playtime.rs src-tauri/crates/gamelib-launch/src/funnel/run.rs src-tauri/crates/gamelib-launch/src/game/readopt.rs | grep -v '^[[:space:]]*//' | grep -c 'start_playing_at_ms'   # the definition and both calls carry the launch hook's instant [HEAD=3 EXPECT==3 @a832fa684]</automated>
    <automated>node -e "const d=JSON.parse(require('fs').readFileSync('src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json','utf8'));console.log(Object.keys(d).length, typeof d['save-upload-sends-no-first-done'])"   # Task 1 adds no delta: dtb's 11 keys [PRE=11 string after dtb EXPECT==11 string]</automated>
    <automated>test "$(git diff --name-only a832fa684 -- src-tauri/crates/gamelib-launch/tests/fixtures)" = "src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json" && test -z "$(git ls-files --others --exclude-standard src-tauri/crates/gamelib-launch/tests/fixtures)"   # exit status: deltas.json (the siblings') is still the only fixture changed since the batch base, nothing added [PRE=0 after dtb EXPECT==0 GUARD MUTATION: edit a recorded lastPlayed in expected/funnel--pairwise-05/events.json]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/funnel/run.rs src-tauri/crates/gamelib-launch/src/funnel/playtime.rs src-tauri/crates/gamelib-launch/src/funnel/session.rs src-tauri/crates/gamelib-launch/src/game/readopt.rs src-tauri/crates/gamelib-launch/tests/funnel.rs; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (five .rs files, no prettier parser), so no npx prettier --check is written; cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @a832fa684 GUARD MUTATION: add src/frontend/screens/Game/GamePage/usePlayTime.ts to the list]</automated>
  </verify>
  <done>
    - A launch whose pre-launch work takes time stores the game's own session: `totalPlayed` grows by the time from
      the launch hook to the end, and `lastPlayed` is the end.
    - The GOG post carries the launch hook's instant and the end. The quit-kill and the re-adopted game count from
      the same instant. `firstPlayed` and runs-for-me are unchanged.
    - The 59 goldens replay with no new delta. `--test funnel` is PRE+2, and `--lib funnel::`, `single_flight`,
      `readopt`, `stub_game`, clippy and rustfmt are unchanged.
    - PRE and RED (exactly the two new tests failing) are recorded in SUMMARY. One commit holds exactly the five
      paths.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The stored total rounds the session to the nearest minute, recorded as a golden delta</name>
  <files>src-tauri/crates/gamelib-launch/src/funnel/playtime.rs, src-tauri/crates/gamelib-launch/tests/funnel.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json</files>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs: `record_session_end` and the module doc's **Play time** sentence, as Task 1 left them.
    - src-tauri/crates/gamelib-launch/tests/funnel.rs:
      - `expected_events`: its first `filter_map` (the per-event `log` reshapes), and dt8's, dt9's, dta's and dtb's passes after it;
      - the module doc's deltas list, with dtb's bullet last;
      - `replay` (how `sessionMs` and `tsStore` seed the rig), `TRACER`, dt7's `case_named`.
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json (11 keys after dtb, one line each).
    - `git show 10cba6fe5 -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json`: the precedent delta's prose shape.
  </read_first>
  <behavior>
    New test `the_stored_total_rounds_the_session_to_the_nearest_minute`:
    - Guard: `case_named(TRACER)` has `tsStore.hasApp` false and `hooks.launch.resolves` true, so its store starts
      empty and the game launches.
    - For each `(session_ms, minutes)` in `(29_000, 0)`, `(30_000, 1)`, `(89_000, 1)`, `(90_000, 2)` and
      `(150_000, 3)`:
      - clone `case_named(TRACER)` and set `scenario.sessionMs` to `session_ms`;
      - replay it with a fresh `used`;
      - the values of its `tsStore` `set` events on `alpha.totalPlayed` equal exactly `[minutes]`;
      - the message names `session_ms`.
    - The floor would answer 0, 0, 1, 1 and 2, so at HEAD the 30 s, 90 s and 150 s rows fail.

    The reshape in `expected_events`:
    - Before the first `filter_map`, read `case_named(id)`'s scenario once:
      - `stored` is `tsStore.totalPlayed` as `f64` when `tsStore.hasApp` is true, else 0. That is what the rig
        seeds, and what the funnel reads back.
      - `session` is `sessionMs / 60000` as `f64`.
    - Inside the `filter_map`, a `tsStore` event whose `key` ends with `.totalPlayed`:
      - assert its recorded value equals the floor of `stored + session`, as an integer. The message names the
        case id and says the recorded total is the TS floor;
      - when the rounded value of `stored + session` differs, note `total-played-rounds-to-the-nearest-minute` and
        set the event's `value` to the rounded integer.
    - Per event and first, so a tail borrowed from a sibling through `expected_events` comes reshaped by its own
      scenario and is never reshaped again.

    Guards that stay green:
    - `golden_funnel_compared_at_its_floor` keeps comparing 59 cases, with the new delta applied to the 46 cases
      with a 90 s session and documented.
    - `--test single_flight` keeps 13: its five play-time goldens record 0, which rounds to 0.

    RED and GREEN:
    - RED: at the code of Task 1, add only the reshape, the delta, the doc bullet and the new test, and run
      `--test funnel`.
      - Every test that compares a play-time write through `expected_events` fails.
      - Expected failing: the new test, `the_tracer_replays_in_the_ts_order`, `golden_funnel_compared_at_its_floor`
        and Task 1's `the_played_time_counts_from_the_launch_hook_not_from_the_pre_launch_work`.
      - Also expected failing, the sibling tests their plans name: dt9's
        `a_rejected_after_script_is_logged_and_the_tail_runs`, dta's
        `a_rejected_gog_playtime_post_is_logged_and_the_tail_runs` and
        `a_rejected_gog_playtime_post_still_uploads_the_saves`, and dtb's
        `a_cloud_saves_upload_sends_syncing_saves_without_a_done_first`.
      - Expected passing: the tests that never reach the tail (dt7's three and dt8's one),
        `the_cross_branch_case_runs_the_after_script_before_the_engine_release`, `the_cases_are_exactly_the_manifest`,
        `every_delta_has_a_reason_of_its_own` and Task 1's GOG post test.
      - Record the actual failing and passing names in SUMMARY. A name that differs from this list because a
        sibling named its test differently is fine; a test outside the play-time tail failing is not.
    - GREEN: `--test funnel` is Task 1's count + 1 passed, 0 failed. `--lib funnel::`, `--test single_flight`,
      `--test readopt` and `--test stub_game` keep their PRE counts.
  </behavior>
  <action>
    RED first: write `deltas.json`, the `tests/funnel.rs` changes and the new test, then run `--test funnel`. Record
    the failing and passing names in SUMMARY, as `<behavior>` lists them. Then change `playtime.rs`.

    `tests/fixtures/golden/funnel/deltas.json`:
    - Add one key, `total-played-rounds-to-the-nearest-minute`. Keep the file valid JSON with one key per line, as
      the existing keys are. Write the prose in the shape of the sibling deltas and a20's:
      - What Rust does (quick 261128-dtc): the stored `totalPlayed` is the stored total plus the session's minutes,
        rounded to the nearest minute (half up). It stays a whole number of minutes.
      - What the TS did: it floored the sum (`Math.floor`), so every session lost up to a minute and a session under
        a minute counted nothing.
      - The cases:
        - the replay checks that each recorded `totalPlayed` is that floor for its case's own `tsStore` and
          `sessionMs`, then compares the rounded value;
        - that is 2 for the recorded 90 s sessions on an empty store and 122 on a stored 120, and the 5 s session
          stays 0.
      - Why the play time's new start needs no delta: the same quick counts the session from the launch hook, and
        the TS recorder's clock moved only inside the launch hook, so every recorded session is unchanged.
      - Why it is never re-recorded: `launcher.ts` was deleted in 88.3-17, so this delta is the cases' record.
    - Edit no other fixture: not `cases.json`, `MANIFEST.json`, any `expected/` file, or
      `golden/single_flight/deltas.json` (still `{}`).

    `tests/funnel.rs`:
    - Add the reshape to `expected_events` as `<behavior>` says.
      - It goes inside the first `filter_map`, next to the `log` reshapes, with the scenario read before the map.
      - Do not change `expected_events`'s signature or any sibling pass after the map.
    - Add the `#[test]` as `<behavior>` says, using `case_named`, `replay` and `TRACER`.
    - In the module doc's **Documented differences** list, add a bullet after dtb's
      `save-upload-sends-no-first-done`: `total-played-rounds-to-the-nearest-minute`. Quick 261128-dtc made the
      stored total round the session to the nearest minute where the TS floored it, so the replay checks each
      recorded `totalPlayed` is the floor, then compares the rounded value.
    - Do not change `FUNNEL_FLOOR`, `replay`, `replay_with`, `timed_tape`, `compare`, `got_plays`, Task 1's tests, or
      any sibling helper or test.

    `playtime.rs`:
    - In `record_session_end`, round the sum instead of flooring it. Keep the expression's shape and change only
      the rounding call, so it reads `(session_minutes + stored_total).round()`. The `as i64` and the `set` stay.
    - Its doc: `totalPlayed` is the stored total plus the session's minutes, rounded to the nearest minute (quick
      261128-dtc). The TS floored it, so every session lost up to a minute. Rust's `round` is `Math.round` for every
      non-negative total.
    - In the module doc's **Play time** sentence, replace the whole-minutes clause (the one naming `Math.floor`).
      The session's minutes are added to the stored total and rounded to the nearest minute, so the store stays
      whole minutes, as the renderer and the GOG server's total read it (quick 261128-dtc). Keep the clause on a
      store that refuses a write.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch` before the checks.

    If a replay disagrees with its golden on any event other than a `totalPlayed` value, stop and report the
    difference in SUMMARY. Do not edit a recorded fixture to make it pass.

    Commit once, staging only the three paths:
    - `git add` the three paths.
    - `git commit -m "fix(quick-261128-dtc): the stored total play time rounds the session to the nearest minute, recorded in golden/funnel/deltas.json" -m "<body>" -- <the three paths>`.
    - The body has three bullets:
      - playtime: `record_session_end` rounds the session to the nearest minute, so the store stays whole minutes;
      - golden: `deltas.json` records `total-played-rounds-to-the-nearest-minute`. The replay checks each recorded
        floor and compares the rounded value, 46 cases. Recorded fixtures are untouched;
      - test: `the_stored_total_rounds_the_session_to_the_nearest_minute` pins 29 s, 30 s, 89 s, 90 s and 150 s.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test funnel   # passed count, 0 failed [PRE=Task 1's count (PRE+2) EXPECT==Task 1's count+1 GUARD MUTATION: put the floor back in record_session_end (the new test, the tracer test, the floor test and the tail-comparing tests fail)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib funnel::   # passed count, 0 failed [PRE=22 EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight   # passed count, 0 failed: its play-time goldens record 0 [PRE=13 EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test readopt   # passed count, 0 failed [HEAD=17 EXPECT==17 @a832fa684]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test stub_game   # passed count, 0 failed [HEAD=15 EXPECT==15 @a832fa684]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/playtime.rs | grep -c '\.floor()'   # code lines still flooring; doc comments excluded [HEAD=1 EXPECT==0 @a832fa684 GUARD MUTATION: restore it]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/playtime.rs | grep -c '(session_minutes + stored_total).round()'   # the stored total rounds the session [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>node -e "const d=JSON.parse(require('fs').readFileSync('src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json','utf8'));const s=JSON.parse(require('fs').readFileSync('src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json','utf8'));console.log(Object.keys(d).length, typeof d['total-played-rounds-to-the-nearest-minute'], typeof d['save-upload-sends-no-first-done'], Object.keys(s).length)"   # valid JSON, key count, the new key, dtb's, and single_flight's still empty [PRE=11 undefined string 0 after dtb EXPECT==12 string string 0]</automated>
    <automated>test "$(git diff --name-only a832fa684 -- src-tauri/crates/gamelib-launch/tests/fixtures)" = "src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json" && test -z "$(git ls-files --others --exclude-standard src-tauri/crates/gamelib-launch/tests/fixtures)"   # exit status: golden/funnel/deltas.json is the only fixture changed since the batch base, nothing added [PRE=0 after dtb EXPECT==0 GUARD MUTATION: edit a recorded totalPlayed in expected/funnel--native-legendary-plain/events.json]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/funnel/playtime.rs src-tauri/crates/gamelib-launch/tests/funnel.rs src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (two .rs files with no parser, deltas.json ignored), so no npx prettier --check is written; cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @a832fa684 GUARD MUTATION: add src/frontend/screens/Game/GamePage/playTimeSummary.ts to the list]</automated>
  </verify>
  <done>
    - The stored total rounds the session to the nearest minute, half up, and stays whole minutes.
    - The 59 golden cases replay, with `total-played-rounds-to-the-nearest-minute` documented and applied to the 46
      cases with a 90 s session, each checked against the TS floor first. No recorded fixture is edited, and
      single_flight's `deltas.json` stays `{}`.
    - `--test funnel` is Task 1's count + 1. `--lib funnel::`, `single_flight`, `readopt`, `stub_game`, clippy and
      rustfmt are unchanged.
    - RED (the failing and passing names) is recorded in SUMMARY. One commit holds exactly the three paths.
  </done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with its Resolution, refresh the graph</name>
  <files>.planning/todos/completed/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md (23 lines)
    - .planning/todos/completed/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md, its `## Resolution` section only. That is dtb's, the sibling shape: a `## Resolution (quick <id>, <date>)` heading, then bold-lead paragraphs in plain prose.
  </read_first>
  <action>
    - Run `git mv .planning/todos/pending/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md .planning/todos/completed/`.
      Use `git mv`, not a copy and a delete.
    - Leave the frontmatter alone. `completed/` is exempt from the todo gate, and the three triage keys are already
      present.
    - Append `## Resolution (quick 261128-dtc, 2026-11-28)`, in the plain prose of the sibling completed todos.
      Cover:
      - **Cause.**
        - `lead` in `funnel/run.rs` took the Play's instant before the cloud-saves download, the engine step and the
          before script. It wrote `lastPlayed`/`totalPlayed` and the GOG post's session from it.
        - `record_session_playtime` did the same for a game the quit's kill ended and for a re-adopted game.
        - `record_session_end` floored the sum. Only runs-for-me counted from the launch hook.
      - **Change.**
        - Every play-time write now counts from the launch hook's instant: the tail, the GOG post, the quit-kill and
          the re-adopted game. `record_session_playtime` takes only that instant.
        - Say why the GOG post moved too: the GOG manager posts whole minutes from the two instants, and
          `usePlayTime` adopts the server total when it is larger than the local one.
        - `firstPlayed` keeps the Play's instant: it is a date, not a duration.
        - The record keeps its `launch_started_at_ms` field for the on-disk format.
      - **Rounding decision.**
        - The stored total now rounds the session to the nearest minute, half up.
        - Keeping the floor was rejected: every session loses up to a minute, and a session under a minute counts
          nothing.
        - Fractional minutes were rejected: the renderer and the GOG server comparison read whole minutes.
        - The GOG manager's own floor of the posted minutes is unchanged, and why that is safe.
      - **Golden.**
        - No recorded case shows the early start, because the TS recorder's clock moved only inside the launch hook.
          So the start needed no delta.
        - The `preLaunchMs` timing seam and two tests over `funnel--pairwise-05` prove the start.
        - `golden/funnel/deltas.json` records `total-played-rounds-to-the-nearest-minute`, applied to the 46 cases
          with a 90 s session after checking each recorded floor.
        - `the_stored_total_rounds_the_session_to_the_nearest_minute` pins the rounding. single_flight is
          unaffected. No recorded file is edited.
      - **TS side and `files:`.**
        - `src/backend/launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`), so nothing on the TS launcher side
          changes.
        - `funnel/run.rs` and `funnel/playtime.rs` carry the fix, with `funnel/session.rs` and `game/readopt.rs`.
      - **Verified.** The counts from Task 1 (`--test funnel` PRE+2, `--lib funnel::`, `single_flight`, `readopt`,
        `stub_game`, clippy and rustfmt clean) and from Task 2 (`--test funnel` +1, the rest unchanged). Add the two
        commit shas.
    - Name no user path.
    - Run `graphify update .` (CLAUDE.md: after modifying code). `graphify-out/` is gitignored, so nothing from it is
      staged.
    - Commit only the rename:
      `git commit -m "docs(quick-261128-dtc): close the played time counted from before the pre-launch work todo" -m "<one line>" -- .planning/todos/pending/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md .planning/todos/completed/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md`.
      End the message with the Co-Authored-By trailer from the session's attribution reminder.
    - Leave PLAN, SUMMARY and STATE to the quick workflow's own docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md && test ! -e .planning/todos/pending/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md   # exit status [HEAD=1 EXPECT==0 @a832fa684]</automated>
    <automated>grep -c '^## Resolution (quick 261128-dtc, 2026-11-28)$' .planning/todos/completed/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md   # the file is absent at HEAD [HEAD=error:2 EXPECT==1 @a832fa684]</automated>
    <automated>grep -c 'total-played-rounds-to-the-nearest-minute\|preLaunchMs\|usePlayTime\|6a42fbb6e' .planning/todos/completed/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md   # the Resolution names the delta, the timing seam, the GOG reason and the TS deletion [HEAD=error:2 EXPECT>=4 @a832fa684]</automated>
    <automated>s=$(git log -1 --format=%s -- .planning/todos/completed/2026-11-28-launch-total-played-counts-from-before-the-pre-launch-work.md) && printf '%s\n' "$s" | grep -c '^docs(quick-261128-dtc)'   # the rename is committed; git's status is captured before the grep [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>pnpm -s planning-gates   # gates passed of 12; the todo gate covers pending/ only [HEAD=12 EXPECT==12 @a832fa684]</automated>
    Formatter: the only path written is under `.planning/` and is prettier-ignored (`{"ignored":true,"inferredParser":null}`, measured on the pending and the completed path), so no `npx prettier --check` is written. It would be a green that proves nothing.
  </verify>
  <done>
    - The todo is in `.planning/todos/completed/`, moved by `git mv` with its history kept.
    - Its Resolution records the cause, the start moved on every path and why the GOG post moved, the rounding
      decision and the alternatives rejected, the timing seam and the delta, the TS decision and the `files:` notes.
    - The rename is committed alone. Planning gates pass 12 of 12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| funnel -> play-time store (`store/timestamp`) | The `lastPlayed` and `totalPlayed` the renderer shows and compares with the GOG server |
| funnel -> GOG manager -> GOG server | The session the GOG playtime post reports, which `usePlayTime` may later copy back into the local store |
| on-disk launch record -> re-adopt | The two instants a record carries across a GameLib restart |
| recorded golden -> replay | The 59 recorded `golden/funnel` cases are the only record of the deleted TS behaviour; one delta reshapes a value in 46 of them |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-dtc-01 | Tampering | `totalPlayed` inflated by the pre-launch work, or deflated by a floor per session | low | mitigate | Task 1 counts every play-time write from `launched_at_ms`. Task 2 rounds. The timed pairwise-05 test and the rounding test assert the stored values |
| T-dtc-02 | Tampering | the GOG server total inflated by the pre-launch work, then copied back into the local store by `usePlayTime` | low | mitigate | The GOG post's first instant is the launch hook's. `the_gog_playtime_post_counts_from_the_launch_hook` asserts both instants |
| T-dtc-03 | Tampering | the on-disk launch record read by a later build | low | mitigate | No field is added or removed. `launch_started_at_ms` stays in `SessionFacts` and `LaunchRecord`; only its play-time use goes. `--test readopt` and `--test stub_game` stay at their counts |
| T-dtc-04 | Tampering | the recorded goldens | medium | mitigate | Only `golden/funnel/deltas.json` changes, with a reason. The reshape asserts each recorded value is the TS floor before replacing it. A `git diff --name-only` gate proves no `expected/`, `cases.json`, `MANIFEST.json` or single_flight `deltas.json` byte moved, and the floor test proves the delta is applied and documented |
| T-dtc-05 | Information Disclosure | log lines | low | accept | No log line is added or changed; the runs-for-me line's text and its seconds are unchanged |
| T-dtc-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded, and `Cargo.lock` is untouched, so there is no legitimacy gate to run |
</threat_model>

<verification>
- Task 1's battery is green on this host:
  - `--test funnel` PRE+2 passed, the 59-case replay among them;
  - `--lib funnel::`, `single_flight`, `readopt` and `stub_game` at their PRE counts;
  - clippy `-D warnings` and `cargo fmt --check` exit 0;
  - no code line in `run.rs` reads the old Play-press name;
  - the tail's write and the GOG post use `launched_at_ms`;
  - `record_session_playtime`'s definition and both calls carry only the launch hook's instant;
  - `deltas.json` still holds dtb's 11 keys and is the only fixture changed.
- Task 2's battery is green on this host:
  - `--test funnel` is Task 1's count + 1, and the other four suites are unchanged;
  - no code line in `playtime.rs` floors, and the sum is rounded;
  - `deltas.json` is valid with 12 keys, and single_flight's is still `{}`.
- PRE and RED were observed before each implementation and are recorded in SUMMARY.
- Task 3's battery: the todo has moved and holds its Resolution, the rename is committed, and the planning gates pass
  12 of 12.
- Nothing is owed to CI alone.
</verification>

<success_criteria>
- A game's played time is the time from the launch hook to the end, on every path that writes it: the tail, the GOG
  post, the quit-kill and the re-adopted game. The save download, the engine step and the before script no longer
  count.
- The stored total rounds the session to the nearest minute and stays whole minutes.
- The 59 golden funnel cases replay. The one changed outcome is a documented delta, checked against the TS floor, and
  no recorded fixture is edited.
- The todo is in `.planning/todos/completed/` with a Resolution section.
</success_criteria>

<output>
Create `.planning/quick/261128-dtc-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-tot/261128-dtc-SUMMARY.md` when done.
</output>
