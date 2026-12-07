---
phase: quick-261128-dta
plan: 01
type: execute
wave: 4
depends_on:
  - "261128-dt7"
  - "261128-dt8"
  - "261128-dt9"
files_modified:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/tests/funnel.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
  - .planning/todos/pending/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md
  - .planning/todos/completed/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md
files_deleted:
  - .planning/todos/pending/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md
autonomous: true
requirements:
  - "quick:261128-dta"

must_haves:
  truths:
    - "A GOG Play whose playtime post fails (`hooks.update_gog_playtime` answers any `Err`) writes one Backend warning to gamelib.log right after the post's hook event. Its text is fixed: `Posting playtime session to server failed for <title> (<app>): <word>`, with the title, the app name and the hook's fixed category word only, and no error text. Then the launch goes on: the recent-game write, the save upload when cloud saves are on and the network is up, and the final `done`"
    - "For `funnel--gog-playtime-post-rejects`, the warning reads `Posting playtime session to server failed for Alpha (gog-app): failed`. The events after it are, event for event, those that `funnel--gog-playtime-posted` writes after its post (`info_recent_add`, then the `done` gameStatusUpdate). The two scenarios differ only in the post's answer, and a test pins that"
    - "With cloud saves on, a failed post still uploads the saves. Take `funnel--pairwise-05`, a GOG launch with saves on and online, set `disablePlaytimeSync: false` and make the post reject. Its events are then its recorded golden with the skipped-post warning replaced by the post's hook event and the new warning. After the warning come the recorded `info_recent_add`, `syncing-saves`, `Uploading saves for Title of gog`, the `syncSaves` hook, `Saves uploaded for Title of gog` and `done`"
    - "Each Play answers as the game ended: `{status: done}` for a game that launched. None is a rejection. The post's Err text is gone from the funnel's code; it had no other caller in src, src-tauri or meta"
    - "`funnel--gog-playtime-post-rejects` still replays inside `golden_funnel_compared_at_its_floor` (59 cases). The change is the documented delta `gog-playtime-failure-runs-the-tail` in `golden/funnel/deltas.json`, applied to that one case and used. No recorded `expected/`, `cases.json` or `MANIFEST.json` byte changes"
    - "The other 58 golden cases replay unchanged. That includes `funnel--gog-playtime-posted`, `funnel--gog-playtime-sync-disabled`, the six GOG pairwise cases, and the dt8 and dt9 cases. `rejection-text-is-a-fixed-word` is still used: six recorded rejections remain (dt8's before-script case, the engine-throws case and the four `launcher.engineStep` cases). `single_flight` still settles a rejected leader's flight"
    - "The todo has moved from `.planning/todos/pending/` to `.planning/todos/completed/` by `git mv`, and gained a `## Resolution (quick 261128-dta, 2026-11-28)` section"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      provides: "The GOG block of the tail answers a failed post with the fixed warning and goes on to `recent_add`, the upload and `done`. The comment above the post and the module doc's GOG-playtime wording are rewritten"
      contains: "Posting playtime session to server failed for"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
      provides: "The `gog-playtime-failure-runs-the-tail` delta. It says why the replay gives the one case that stops at its GOG post the warning, the tail of its recorded sibling, and that sibling's `done`"
      contains: "gog-playtime-failure-runs-the-tail"
    - path: src-tauri/crates/gamelib-launch/tests/funnel.rs
      provides: "`GOG_POSTED_CASE`, `stops_at_gog_post`, the reshape in `expected_events` and `expected_plays`, and the module-doc bullet. Two tests: `a_rejected_gog_playtime_post_is_logged_and_the_tail_runs` (the golden case, with a scenario guard) and `a_rejected_gog_playtime_post_still_uploads_the_saves` (pairwise-05 with the post rejected)"
      contains: "a_rejected_gog_playtime_post_still_uploads_the_saves"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      to: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      via: "lead tail: hooks.update_gog_playtime(..) Err(HookError(word)) -> Backend warning -> recent_add -> (auto_sync_saves && online) sync_saves -> send_status(done) -> Ok(Done)"
      pattern: "Posting playtime session to server failed for"
    - from: src-tauri/crates/gamelib-launch/tests/funnel.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/expected/funnel--gog-playtime-posted/events.json
      via: "expected_events reshapes a golden that stops at its GOG post with the events of GOG_POSTED_CASE after its post, read through expected_events so later deltas reach them too; expected_plays answers GOG_POSTED_CASE's plays"
      pattern: "GOG_POSTED_CASE"
    - from: src-tauri/crates/gamelib-launch/tests/funnel.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
      via: "expected_events and expected_plays note `gog-playtime-failure-runs-the-tail`; golden_funnel_compared_at_its_floor requires every applied delta documented and every documented delta applied"
      pattern: "gog-playtime-failure-runs-the-tail"
---

<objective>
A GOG playtime post that fails no longer rejects the launch. The funnel catches it as the TS caught the recent-game
write: it logs one fixed warning and goes on to the recent-game write, the save upload and `done`. The Play answers
as the game ended. Then close the todo.

What the code does today (measured at `a832fa684`, `src-tauri/crates/gamelib-launch/src/funnel/run.rs`). dt7, dt8
and dt9 will have shifted the line numbers, so find each spot by its text.
- The GOG block of the tail is at 735-749, after `play_times.record_session_end`. It is guarded by
  `runner == RunnerName::Gog && !sidecar_lost`.
  - With `disable_playtime_sync` set, it writes the `Posting playtime session to server skipped - playtime sync
    disabled` warning.
  - Otherwise it awaits `hooks.update_gog_playtime(..)` and `map_err`s the hook's word into
    `launch:gog-playtime:{word}` with `?`. The comment above it reads `A rejected post rejects the whole launch in
    the TS: the rest of the tail is skipped (D-20).`
- So a failed post skips `recent_add`, the upload and the final `done`. The card is left on "playing", the game
  never joins the recent list, and the Play rejects. Play time, runs-for-me, presence and the blocker are already
  done by then. `play_times.record_session_end` runs before the post, so `playtime.rs` is untouched by the failure.
- The module doc (lines 20-24) lists "a failed ... GOG playtime post" among the D-20 rejections that leave "exactly
  what the TS left undone undone". dt7, dt8 and dt9 take the Wine check, the before script and the after script out
  of that list. The GOG post is still in it.
- The TS was the same. `git show 6a42fbb6e~1:src/backend/launcher.ts` lines 402-419 show the post awaited bare at
  405-407 and the recent-game write right after it, caught with `logWarning(['Recording recent game failed:',
  error], LogPrefix.Backend)` at 415-419.
- The Err text has no other occurrence in `src`, `src-tauri` or `meta` (grep at `a832fa684`: `run.rs:747` only). No
  frontend, TS gate or Rust test matches it.

Which words reach the funnel:
- In production, the shell's `SidecarManagerHooks::update_gog_playtime` (`src-tauri/src/launch_dispatch.rs`) answers
  `sidecar` for a rejected TS call or a missing sidecar, and `bad-reply` for a reply other than `true`.
- The test double `RecordingHooks::update_gog_playtime` answers `failed` for every scripted rejection.
- A `ManagerHooks` with no body for the op answers `unavailable`. The TS always made the post (no `?.`), so no word
  means "nothing to do". Every word gets the warning.
- The TS handler (`src/backend/launchrust/funnelHooks.ts`, `update_gog_playtime`) writes no error line of its own.
  So the funnel's warning is the only line, unlike `saves_line`, which stays quiet for `failed`.

Claude's discretion, recorded here:
- The warning is `Level::Warning`, `Prefix::Backend`, text
  `Posting playtime session to server failed for {title} ({app_name}): {word}`.
  - It follows the GOG block's existing `Posting playtime session to server skipped ...` line, and the
    `<what> failed: <reason>` shape of the recent-game warning. The todo says "catch the post as the recent-game
    write is caught".
  - It carries the title and app name, as dt9's warning does, and the hook's fixed word, as the release and
    recent-game warnings do (T-88.3-09, T-88.2-14).
- Nothing else in the tail moves. The upload's first `done` is dtb's item and play-time start is dtc's.

The golden covers this exit: `funnel--gog-playtime-post-rejects` (gog `gog-app`, title `Alpha`, linux, native,
`autoSyncSaves: false`, `updateGOGPlaytime.rejects`). Measured at `a832fa684`:
- Its scenario equals `funnel--gog-playtime-posted`'s in every key except `hooks.updateGOGPlaytime` (`rejects` vs
  `resolves: null`). The `id` and the `note` differ too.
- Its recorded events end with the `hook` `updateGOGPlaytime` event (`args` the two ISO instants). No `bus` event
  follows it. Its `result.json` is one Play `{rejected: "gog is unreachable"}`.
- It is the only one of the 59 cases whose last non-`bus` event is the `updateGOGPlaytime` hook event, and the only
  one scripting `updateGOGPlaytime.rejects`.
- Through today's `expected_events`, `funnel--gog-playtime-posted`'s events after its `updateGOGPlaytime` hook event
  are two: `rust` `info_recent_add` `[{appName: gog-app, title: Alpha, runner: gog}]`, then `frontend`
  `gameStatusUpdate` `{appName: gog-app, runner: gog, status: done}`. Its `result.json` is `{status: done}`.

So, as dt8, dt9 and quick 261128-a20 did, the change is a delta in `golden/funnel/deltas.json`, and the replay
reshapes the golden from that recorded sibling. No recorded file is edited.

The golden case has no cloud saves, so it cannot show the upload the todo names. `funnel--pairwise-05` can:
- It is gog `gog-app`, title `Title of gog`, linux, native, online, with `autoSyncSaves: true`,
  `disablePlaytimeSync: true` and `launch.resolves: true`. Its result is `{status: done}`.
- `facts.global.disable_playtime_sync` is read at one place only (`run.rs:736`, grep at `a832fa684`). Flipping it
  changes only the GOG block's branch: the skipped-post warning (filtered index 23 of 31) becomes the post.
- After that warning, its recorded tail is `info_recent_add`, `done`, `syncing-saves`,
  `Uploading saves for Title of gog`, the `syncSaves` hook (`--skip-download`), `Saves uploaded for Title of gog`
  and `done`.
- A non-golden test (dt7's pattern) scripts the rejection over it and compares against that recorded tail, read
  through `expected_events`. dtb (the first `done` of a cloud-saves launch) runs next, and its delta reaches this
  test with no second edit.

Built on dt7, dt8 and dt9 (all run first, same files):
- dt7 adds `case_named(id)` (and `replay_with`, `release_tail`).
- dt8 adds the before-script reshape and its delta.
- dt9 adds `FULL_TAIL_CASE`, `stops_at_after_script`, the after-script reshape in `expected_events` and
  `expected_plays`, the delta `after-script-failure-runs-the-tail` and its module-doc bullet.
- This plan reuses `case_named` and adds its reshape beside dt9's. It redefines nothing.
- `replay_with` is not needed: `replay` already scripts `updateGOGPlaytime.rejects` through
  `with_update_gog_playtime`.

Purpose: a GOG game whose playtime post fails still joins the recent list, still uploads its saves, and its card
leaves "playing".
Output: the funnel fix, the delta and its replay reshape, and two tests (one commit). Then the todo is closed (a
second commit).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md
@.planning/quick/261128-dt7-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-win/261128-dt7-PLAN.md
@.planning/quick/261128-dt8-fix-the-todo-at-planning-todos-pending-2026-11-28-rejected-b/261128-dt8-PLAN.md
@.planning/quick/261128-dt9-fix-the-todo-at-planning-todos-pending-2026-11-28-rejected-a/261128-dt9-PLAN.md
@src-tauri/crates/gamelib-launch/src/funnel/run.rs
@src-tauri/crates/gamelib-launch/tests/funnel.rs

Host and tree facts (encode, do not rediscover):
- Windows host, Git Bash, sequential on `main`, no worktree. dt7, dt8 and dt9 have landed before this runs. dtb to
  dth follow on this checkout, and another session may commit at the same time.
- The tree holds unrelated untracked files (`.planning/debug/*`, `.planning/quick-batches/`, other quick dirs,
  another pending todo). Stage and commit explicit paths only. Never `git add -A`, `git add .` or `git commit -a`.
  Commit with the paths as a pathspec (`git commit -m ... -- <paths>`).
- Never `git checkout -- <file>`: the husky post-checkout hook runs `pnpm i`. To revert a file use
  `git show HEAD:<path> > <path>`.
- `python3` on this host is the Microsoft Store stub. Use `python -I` (or `node -e`).
- `tests/funnel.rs` has no cfg gate and runs here. Nothing in this plan is owed to CI alone.
- Rust shutdown contract: no new spawn, task, timer or exit work. The tail that now runs after a failed post is the
  bounded tail a successful post runs. The launch task's `Shutdown` registrant and biased `select!` still drop it at
  exit.
- Later siblings edit the same tail: dtb the upload block's first `done`, dtc `start_ms` and the play-time writes,
  dth the `session.quit_killed()` branch. Touch only the GOG block, the comment above the post and the module doc's
  GOG-playtime wording.

Measured at `a832fa684` (before dt7):
- `--test funnel` 5 passed, `--lib funnel::` 22, `--test single_flight` 13.
- clippy (`+1.99.1`, `-D warnings`) exit 0, `cargo fmt --check` exit 0, `pnpm -s planning-gates` 12/12.
- Once they land, dt7 expects `--test funnel` 8, dt8 expects 9 and dt9 expects 10.
- Measure the pre-change counts again before editing (PRE below) and record them in SUMMARY.

Prettier facts (`npx prettier --file-info`, measured at `a832fa684` for this plan):
- `run.rs` and `tests/funnel.rs` report `{ "ignored": false, "inferredParser": null }`. There is no parser for
  `.rs`, so `--check` would exit 2.
- `golden/funnel/deltas.json`, the pending todo path and the completed todo path report
  `{ "ignored": true, "inferredParser": null }`.
- So no `npx prettier --check` is written into these verify blocks: it would fail, or be a green that proves nothing.
  `cargo fmt --check` is the `.rs` formatter check, and a `--file-info` loop proves the claim.

Source coverage:

| Source | Item | Covered by |
|--------|------|------------|
| GOAL (todo Problem) | A rejected post skips the recent-game write | Task 1 (`info_recent_add` follows the warning; both tests) |
| GOAL (todo Problem) | It skips the save upload | Task 1 (`a_rejected_gog_playtime_post_still_uploads_the_saves`: `syncing-saves`, the `syncSaves` hook and `Saves uploaded` follow) |
| GOAL (todo Problem) | It skips the final `done`, so the renderer never hears the launch ended | Task 1 (the last event is the `done` gameStatusUpdate; both tests) |
| GOAL (todo Problem) | The Rust funnel answers the gog-playtime Err after the same events | Task 1 (the `map_err(..)?` removed, the Play answers `done`) |
| GOAL (todo Fix) | Catch the post as the recent-game write is caught, log a warning, carry on | Task 1 (the fixed Backend warning, then the unchanged tail) |
| GOAL (todo `files:`) | `launcher.ts`, `playtime.rs` | Task 2 Resolution: `launcher.ts` deleted in `6a42fbb6e`; `playtime.rs` unchanged, its session-end write runs before the post |
| GOAL (todo `found_by`) | case `funnel--gog-playtime-post-rejects` | Task 1 (delta `gog-playtime-failure-runs-the-tail`, replay reshape) |
| CONTEXT (planner brief) | Golden-delta convention, reuse dt7-dt9 helpers | Task 1 (new delta, no recorded file edited, `case_named` reused, reshape beside dt9's) |
| CONTEXT (planner brief) | Move the todo to `completed/` | Task 2 (`git mv` plus `## Resolution`) |
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A GOG playtime post that fails is logged and the rest of the tail runs, recorded as a golden delta</name>
  <files>src-tauri/crates/gamelib-launch/src/funnel/run.rs, src-tauri/crates/gamelib-launch/tests/funnel.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json</files>
  <precondition>dt9 has landed: `grep -c 'after-script-failure-runs-the-tail' src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json` is 1 and `grep -cE 'fn (case_named|stops_at_after_script)\(' src-tauri/crates/gamelib-launch/tests/funnel.rs` is 2; halt if not.</precondition>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs:
      - the module doc (lines 1-24 at HEAD, as dt7, dt8 and dt9 left them);
      - the tail from `play_times.record_session_end` through the end of `lead`: the GOG block, `recent_add`, the upload block and the final `send_status(.., "done")`;
      - `recent_add` and `saves_line` (the warning shapes to follow).
    - src-tauri/crates/gamelib-launch/tests/funnel.rs:
      - the module doc's deltas list, with dt8's and dt9's bullets;
      - the consts (`TRACER`, dt9's `FULL_TAIL_CASE`) and dt7's `case_named`;
      - dt9's `stops_at_after_script`;
      - `replay` (its `updateGOGPlaytime` arm: any `rejects` scripts `with_update_gog_playtime(Err(..))`);
      - `expected_events` and `expected_plays`, with dt8's and dt9's reshapes;
      - dt9's test `a_rejected_after_script_is_logged_and_the_tail_runs` (the shape to copy).
    - src-tauri/crates/gamelib-launch/src/hooks.rs: `RecordingHooks::update_gog_playtime` only (it tapes the `hook` `updateGOGPlaytime` event, then answers `HookError("failed")` for any scripted `Err`). Do not edit it.
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json (9 keys after dt9, one line each).
    - The golden files, read only:
      - `expected/funnel--gog-playtime-post-rejects/{events,result}.json`;
      - `expected/funnel--gog-playtime-posted/{events,result}.json`;
      - `expected/funnel--pairwise-05/{events,result}.json`;
      - the three cases in `cases.json`.
  </read_first>
  <behavior>
    New test `a_rejected_gog_playtime_post_is_logged_and_the_tail_runs` in `tests/funnel.rs`:
    - Setup: `id = "funnel--gog-playtime-post-rejects"`, `case = case_named(id)`, `sibling = case_named(GOG_POSTED_CASE)`.
    - Scenario guard: clone both `scenario` values and remove `hooks.updateGOGPlaytime` from each. The two must then
      be equal. The message names both ids, so a re-recorded sibling that drifts says which borrowing broke. Also
      assert the case's `hooks.updateGOGPlaytime` has `rejects` and the sibling's does not.
    - Replay: `got = replay(&case, &used)`. Let `p` be the index in `got.events` of the `hook` event whose `hook` is
      `updateGOGPlaytime`.
    - Prefix: `got.events[..=p]` equals `expected_events(id, &used)[..=p]`, the recorded prefix as recorded.
    - Warning: `got.events[p + 1]` equals
      `{"kind":"log","level":"warning","prefix":"Backend","text":"Posting playtime session to server failed for Alpha (gog-app): failed"}`.
    - Tail: `got.events[p + 2..]` equals the events of `expected_events(GOG_POSTED_CASE, &used)` after that case's
      `updateGOGPlaytime` hook event. Also assert that slice holds the `rust` `info_recent_add` event and ends with
      the `frontend` `gameStatusUpdate` `done`, so the test reads as the todo's list.
    - Plays: `got.plays` equals exactly `[{"status": "done"}]`. Do not pass it through `got_plays`.

    New test `a_rejected_gog_playtime_post_still_uploads_the_saves` in `tests/funnel.rs`:
    - Setup: `base = "funnel--pairwise-05"`, `case = case_named(base)`.
    - Guard: the scenario has `runner` `gog`, `online` true, `gameSettings.autoSyncSaves` true,
      `globalSettings.disablePlaytimeSync` true, `hooks.launch.resolves` true, no `hooks.syncSaves.rejects` and no
      `goesOfflineDuringGetSettings`. Each message names the key.
    - Script the failure: set `scenario.globalSettings.disablePlaytimeSync` to `false` and
      `scenario.hooks.updateGOGPlaytime` to `{"rejects": "gog is unreachable"}`.
    - Expected and replay: `want = expected_events(base, &used)`. Let `w` be the index in `want` of the `log` event
      whose text is `Posting playtime session to server skipped - playtime sync disabled`. Then
      `got = replay(&case, &used)`.
    - Prefix: `got.events[..w]` equals `want[..w]`.
    - Post: `got.events[w]` is a `hook` event with `hook` `updateGOGPlaytime` and `runner` `gog`.
    - Warning: `got.events[w + 1]` equals the warning with
      `Posting playtime session to server failed for Title of gog (gog-app): failed`.
    - Tail: `got.events[w + 2..]` equals `want[w + 1..]`. Assert that slice holds the `hook` `syncSaves` event and
      the `log` `Saves uploaded for Title of gog`, and ends with the `frontend` `gameStatusUpdate` `done`.
    - Plays: `got.plays` equals exactly `[{"status": "done"}]`.
    - This is not a golden case and uses no delta. Its `used` is its own.

    Guards that stay green:
    - `golden_funnel_compared_at_its_floor` keeps comparing 59 cases, now with `gog-playtime-failure-runs-the-tail`
      applied to the one case and documented.

    RED and GREEN:
    - RED: at the code of HEAD (dt9 landed), add only the tests, the reshape and the delta. Three tests fail: the two
      new tests and `golden_funnel_compared_at_its_floor` (got ends at the post's hook event and the play is a
      `rejected` entry). Every other test of `--test funnel` passes.
    - GREEN: `--test funnel` is PRE + 2 passed, 0 failed. `--lib funnel::` and `--test single_flight` keep their PRE
      counts.
  </behavior>
  <action>
    Measure PRE first. Run `--test funnel`, `--lib funnel::` and `--test single_flight`, and record the three passed
    counts in SUMMARY (expected 10, 22 and 13 after dt9).

    Then RED. Write `deltas.json`, the `tests/funnel.rs` changes and the two new tests, and run `--test funnel`.
    Record in SUMMARY which tests fail (the two new tests and the floor test) and that the rest pass. Then change
    `run.rs`.

    `tests/fixtures/golden/funnel/deltas.json`:
    - Add one key, `gog-playtime-failure-runs-the-tail`. Keep the file valid JSON with one key per line, as the
      existing keys are. Write the prose in the shape of dt9's and a20's deltas:
      - What Rust does (quick 261128-dta): a GOG playtime post that fails is a logged warning, and the rest of the
        launch runs. Rust writes the fixed Backend warning (name its text with `<title> (<app>)` and `<word>`), then
        the recent-game write, the save upload when it is on, and `done`. The Play answers as the game ended
        (`done`), not as a rejection.
      - What the TS did: it awaited `updateGOGPlaytime` without a catch, while the recent-game write right after it
        was caught. So the recent-game write, the upload and `done` were skipped, and the Play rejected with the
        manager's message. The case's note records this as D-20.
      - The case: `funnel--gog-playtime-post-rejects` is the one recorded case that stops at its GOG post. The
        replay appends the warning after its recorded post, with the word `failed` (the recording hooks' word for a
        TS call that threw). Then it appends the events after the post of `funnel--gog-playtime-posted`, whose
        scenario differs only in the post's answer (a test pins that), and compares the Play with that case's
        `done`. Every recorded event up to and including the post is compared as recorded.
      - Why it is never re-recorded: `launcher.ts` was deleted in 88.3-17, so this delta is the case's record.
    - Edit no other fixture. That means not `cases.json` (its D-20 note stays as recorded), not `MANIFEST.json`, and
      not any `expected/` file.
    - Do not edit the existing `rejection-text-is-a-fixed-word` text. It describes the TS, and six other recorded
      rejections still use it.

    `tests/funnel.rs`:
    - Add `const GOG_POSTED_CASE: &str = "funnel--gog-playtime-posted";` next to dt9's `FULL_TAIL_CASE`. Its doc line:
      the recorded case whose scenario differs from `funnel--gog-playtime-post-rejects` only in the post's answer,
      so its events after the post are the tail that case now runs (quick 261128-dta).
    - Add `fn stops_at_gog_post(events: &[Value]) -> bool`, next to dt9's `stops_at_after_script`. It holds when the
      last event whose kind is not `bus` is a `hook` event with `hook == "updateGOGPlaytime"`. It works on the raw
      and the filtered list alike.
    - In `expected_events`, after dt9's after-script reshape, add the GOG reshape:
      - Condition: `stops_at_gog_post` holds for the built list.
      - Note `gog-playtime-failure-runs-the-tail`.
      - Read `sibling = expected_events(GOG_POSTED_CASE, used)`. Find its `hook` `updateGOGPlaytime` event, and panic
        naming `GOG_POSTED_CASE` if it is absent.
      - The new list is the built list, then the warning event, then the sibling's events after its post. Build the
        warning from `case_named(id)`'s scenario `title` and `appName`: kind `log`, level `warning`, prefix
        `Backend`, and the fixed text with the word `failed`.
      - The recursion ends at once, because the sibling does not stop at its post.
      - Do not change `expected_events`'s signature or dt8's and dt9's reshapes.
    - In `expected_plays`, next to dt9's early branch, read the case's raw `events.json`. When `stops_at_gog_post`
      holds, note `gog-playtime-failure-runs-the-tail` and return `expected_plays(GOG_POSTED_CASE, used)` (its
      `[{status: done}]`). Do not change its signature.
    - Add the two `#[test]`s as `<behavior>` says, using `case_named`, `replay` and `expected_events`. Factor the
      warning into a small `fn gog_post_warning(title: &str, app_name: &str) -> Value` if both tests and the reshape
      use it. The word is always `failed` here.
    - In the module doc's **Documented differences** list, add a bullet after dt9's
      `after-script-failure-runs-the-tail` bullet. The bullet: `gog-playtime-failure-runs-the-tail`. Quick
      261128-dta made a GOG playtime post that fails a logged warning after which the tail runs, so the replay gives
      the one case that stops there the warning, the tail of `funnel--gog-playtime-posted` and its `done`.
    - Then add one sentence to the module doc's paragraph on non-golden tests (dt7's): one more test scripts a
      rejected post over `funnel--pairwise-05` to show the save upload still runs, compared against that golden's
      own tail.
    - Do not change `FUNNEL_FLOOR`, `replay`, `replay_with`, `compare`, `got_plays`, dt7's helpers or tests, or
      dt8's and dt9's tests.

    `run.rs`:
    - In the GOG block of the tail (the `else` of `if facts.global.disable_playtime_sync`), replace the `.map_err(..)?`
      on the post with a match on its result. On `Err(HookError(word))`, write one
      `ctx.log_sink.general(Prefix::Backend, Level::Warning, ..)` line with the text
      `Posting playtime session to server failed for {title} ({app_name}): {word}`. On `Ok(())`, do nothing. Then
      fall through to `recent_add` as now.
    - Every word gets the warning, `unavailable` included: the TS always made the post, so no word means "nothing to
      do". Do not route it through `escaped`, which treats `unavailable` as nothing to do and returns an Err for the
      rest.
    - Nothing else in the tail changes. The play-time record, the presence clear, `release_display_sleep`, the
      session-end write, the skip warning, `recent_add`, the upload and the final `done` stay as they are, in their
      order.
    - Rewrite the comment above the post. A post that fails is caught as the recent-game write is: the funnel logs
      the fixed warning with the hook's word and runs the rest of the tail (quick 261128-dta). The TS let it reject
      the launch, skipping the recent-game write, the upload and `done` (D-20).
    - In the module doc's rejection paragraph (lines 20-24, as dt7, dt8 and dt9 left them), take the GOG playtime
      post out of the list of rejections "leaving exactly what the TS left undone undone". The engine-step text
      stays as it reads, and so do dt7's, dt8's and dt9's sentences. Add one sentence: a GOG playtime post that
      fails is no longer a rejection; the funnel logs a fixed warning and runs the rest of the tail, and the Play
      answers as the game ended (quick 261128-dta). If removing the post leaves the list's wording ungrammatical,
      fix only that wording.
    - Leave the Wine-check block, the scripts, the presence call, the `session.quit_killed()` branch, the upload
      block and `playtime.rs` untouched. They belong to dt7, dt8, dt9 and later siblings.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch` before the checks.

    If a replay disagrees with the sibling's tail on an event while the scenario guard passes, stop and report the
    difference in SUMMARY. The same goes for pairwise-05's tail. Do not edit a recorded fixture or pick a different
    sibling to make it pass.

    Commit once, staging only the three paths:
    - `git add` the three paths.
    - `git commit -m "fix(quick-261128-dta): a GOG playtime post that fails is logged and the rest of the launch tail runs, recorded in golden/funnel/deltas.json" -m "<body>" -- <the three paths>`.
    - The body has three bullets:
      - funnel: a failed post writes the fixed warning with the hook's word and the tail goes on to the recent-game
        write, the upload and `done`; the Play answers as the game ended;
      - golden: `deltas.json` records `gog-playtime-failure-runs-the-tail`, and the replay gives
        `funnel--gog-playtime-post-rejects` the warning and the tail of `funnel--gog-playtime-posted`; recorded
        fixtures are untouched;
      - tests: `a_rejected_gog_playtime_post_is_logged_and_the_tail_runs` pins the order, the warning, the play and
        the scenario match; `a_rejected_gog_playtime_post_still_uploads_the_saves` pins the upload after a failed
        post against `funnel--pairwise-05`'s recorded tail.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test funnel   # passed count, 0 failed [PRE=10 after dt9, measured first EXPECT==PRE+2 GUARD MUTATION: put the map_err(..)? back on the post (both new tests and golden_funnel_compared_at_its_floor fail)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib funnel::   # passed count, 0 failed [PRE=22 EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight   # passed count, 0 failed: a rejected leader still settles its flight [PRE=13 EXPECT==PRE]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -c 'gog-playtime:'   # code lines still answering the post's Err text; doc comments excluded [HEAD=1 EXPECT==0 @a832fa684 GUARD MUTATION: restore the map_err]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -c 'Posting playtime session to server failed for'   # the warning's code line [HEAD=0 EXPECT==1 @a832fa684 GUARD MUTATION: delete the warning]</automated>
    <automated>node -e "const d=JSON.parse(require('fs').readFileSync('src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json','utf8'));console.log(Object.keys(d).length, typeof d['gog-playtime-failure-runs-the-tail'], typeof d['after-script-failure-runs-the-tail'], typeof d['rejection-text-is-a-fixed-word'])"   # valid JSON, key count, the new key, dt9's and the kept rejection delta [PRE=9 undefined string string after dt9 EXPECT==10 string string string]</automated>
    <automated>test "$(git diff --name-only a832fa684 -- src-tauri/crates/gamelib-launch/tests/fixtures)" = "src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json" && test -z "$(git ls-files --others --exclude-standard src-tauri/crates/gamelib-launch/tests/fixtures)"   # exit status: deltas.json is the only fixture changed since the batch base, nothing added; no expected/, cases.json or MANIFEST.json edit [PRE=0 after dt9 EXPECT==0 GUARD MUTATION: edit the case's note in cases.json]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/funnel/run.rs src-tauri/crates/gamelib-launch/tests/funnel.rs src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (two .rs files with no parser, deltas.json ignored), so no npx prettier --check is written; cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @a832fa684 GUARD MUTATION: add src/backend/launchrust/funnelHooks.ts to the list]</automated>
  </verify>
  <done>
    - A GOG playtime post that fails writes the fixed warning with the hook's word. The tail then runs the
      recent-game write, the save upload when it is on, and `done`. The Play answers `done` for a game that
      launched.
    - The 59 golden cases replay, with `gog-playtime-failure-runs-the-tail` documented and applied to its one case.
      No recorded fixture is edited.
    - `--test funnel` is PRE+2 passed. `--lib funnel::`, `single_flight`, clippy and rustfmt are unchanged.
    - PRE and RED (the two new tests and the floor test failing, the rest passing) are recorded in SUMMARY. One
      commit holds exactly the three paths.
  </done>
</task>

<task type="auto">
  <name>Task 2: Close the todo with its Resolution, refresh the graph</name>
  <files>.planning/todos/completed/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md (21 lines)
    - .planning/todos/completed/2026-11-28-rejected-after-launch-script-skips-the-whole-launch-tail.md, its `## Resolution` section only. That is dt9's, the sibling shape: a `## Resolution (quick <id>, <date>)` heading, then bold-lead paragraphs in plain prose.
  </read_first>
  <action>
    - Run `git mv .planning/todos/pending/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md .planning/todos/completed/`.
      Use `git mv`, not a copy and a delete.
    - Leave the frontmatter alone. `completed/` is exempt from the todo gate, and the three triage keys are already
      present.
    - Append `## Resolution (quick 261128-dta, 2026-11-28)`, in the plain prose of the sibling completed todos.
      Cover:
      - **Cause.** In the tail of `lead` in `funnel/run.rs`, the GOG block `map_err`ed the post's word into the
        launch's Err text and returned it with `?`, as the TS awaited `updateGOGPlaytime` bare. Name what was
        skipped: the recent-game write, the save upload and `done`. Note that the play time, runs-for-me, presence
        and the blocker were already done by then.
      - **Change.**
        - A failed post now writes the fixed Backend warning. Quote its text with `<title> (<app>)` and `<word>`.
        - The tail goes on unchanged, and the Play answers as the game ended, no longer as a rejection. The old text
          had no other caller.
        - Every word gets the warning, `unavailable` included, because the TS always made the post. The words are
          `sidecar` and `bad-reply` from the shell, and `failed` from the test double.
      - **Golden.**
        - `funnel--gog-playtime-post-rejects` covers this exit.
        - `golden/funnel/deltas.json` now records `gog-playtime-failure-runs-the-tail`.
        - The replay gives that one case the warning and the tail of `funnel--gog-playtime-posted`, whose scenario
          differs only in the post's answer. No recorded file is edited.
        - `a_rejected_gog_playtime_post_is_logged_and_the_tail_runs` pins the order, the warning, the play and the
          match.
        - `a_rejected_gog_playtime_post_still_uploads_the_saves` scripts a rejected post over `funnel--pairwise-05`,
          because the golden case has no cloud saves. It shows the upload still runs, against that golden's own
          recorded tail.
      - **TS side and `files:`.**
        - `src/backend/launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`), so nothing on the TS side changes.
        - The sidecar handler (`launchrust/funnelHooks.ts`) still rejects the call, which the shell maps to its
          fixed word. It writes no error line of its own, so the funnel's warning is the line.
        - `playtime.rs` needed no change: its session-end write runs before the post.
      - **Verified.** The counts from Task 1 (`--test funnel` PRE+2, `--lib funnel::`, `single_flight`, clippy and
        rustfmt clean) and Task 1's commit sha.
    - Name no user path.
    - Run `graphify update .` (CLAUDE.md: after modifying code). `graphify-out/` is gitignored, so nothing from it is
      staged.
    - Commit only the rename:
      `git commit -m "docs(quick-261128-dta): close the rejected GOG playtime post todo" -m "<one line>" -- .planning/todos/pending/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md .planning/todos/completed/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md`.
      End the message with the Co-Authored-By trailer from the session's attribution reminder.
    - Leave PLAN, SUMMARY and STATE to the quick workflow's own docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md && test ! -e .planning/todos/pending/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md   # exit status [HEAD=1 EXPECT==0 @a832fa684]</automated>
    <automated>grep -c '^## Resolution (quick 261128-dta, 2026-11-28)$' .planning/todos/completed/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md   # the file is absent at HEAD [HEAD=error:2 EXPECT==1 @a832fa684]</automated>
    <automated>grep -c 'gog-playtime-failure-runs-the-tail\|funnel--gog-playtime-posted\|funnel--pairwise-05\|6a42fbb6e' .planning/todos/completed/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md   # the Resolution names the delta, the sibling, the saves case and the TS deletion [HEAD=error:2 EXPECT>=4 @a832fa684]</automated>
    <automated>s=$(git log -1 --format=%s -- .planning/todos/completed/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md) && printf '%s\n' "$s" | grep -c '^docs(quick-261128-dta)'   # the rename is committed; git's status is captured before the grep [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>pnpm -s planning-gates   # gates passed of 12; the todo gate covers pending/ only [HEAD=12 EXPECT==12 @a832fa684]</automated>
    Formatter: the only path written is under `.planning/` and is prettier-ignored (`{ "ignored": true, "inferredParser": null }`, measured on the pending and the completed path), so no `npx prettier --check` is written. It would be a green that proves nothing.
  </verify>
  <done>
    - The todo is in `.planning/todos/completed/`, moved by `git mv` with its history kept.
    - Its Resolution records the cause, the change, the golden delta and its sibling, both tests, the TS decision
      and the `files:` notes.
    - The rename is committed alone. Planning gates pass 12 of 12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| sidecar / GOG manager -> funnel (`HookError` word) | The playtime post fails across the sidecar (`sidecar`, `bad-reply`) or in a double (`failed`, `unavailable`) |
| funnel -> frontend status, recent list, cloud saves | What a GOG launch whose post failed leaves unsent, unwritten or not uploaded |
| funnel -> gamelib.log | The new warning line |
| recorded golden -> replay | The 59 recorded `golden/funnel` cases are the only record of the deleted TS behaviour; a delta reshapes one from a recorded sibling |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-dta-01 | Denial of Service | frontend status never reaching `done` after a failed post (card stuck on "playing") | medium | mitigate | The tail's final `send_status(done)` now runs. Both new tests and the golden replay assert it is the last frontend event |
| T-dta-02 | Tampering | local saves never uploaded after a failed post | medium | mitigate | The upload block now runs. `a_rejected_gog_playtime_post_still_uploads_the_saves` asserts the `syncSaves` hook (`--skip-download`) and `Saves uploaded` follow the warning |
| T-dta-03 | Repudiation | the game missing from the recent list | low | mitigate | `recent_add` now runs. Both tests assert the `info_recent_add` event |
| T-dta-04 | Information Disclosure | the new gamelib.log warning | medium | mitigate | Fixed text with the title, the app name and the hook's fixed category word only (T-88.3-09, T-88.2-14). The shell's `HookError` never carries the manager's error text. The tests assert the exact line |
| T-dta-05 | Tampering | the recorded goldens | medium | mitigate | Only `deltas.json` changes, with a reason. A `git diff --name-only` gate proves no `expected/`, `cases.json` or `MANIFEST.json` byte moved. The floor test proves the delta is applied and documented, and the scenario guard proves the borrowed sibling still matches |
| T-dta-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded, and `Cargo.lock` is untouched, so there is no legitimacy gate to run |
</threat_model>

<verification>
- Task 1's battery is green on this host:
  - `--test funnel` PRE+2 passed, the 59-case replay among them;
  - `--lib funnel::` and `single_flight` at their PRE counts;
  - clippy `-D warnings` and `cargo fmt --check` exit 0;
  - no code line answers the post's Err text, and the warning is on one code line;
  - `deltas.json` is valid with 10 keys, `rejection-text-is-a-fixed-word` is kept, and it is the only fixture changed
    since the batch base.
- PRE and RED were observed before the implementation and are recorded in SUMMARY.
- Task 2's battery: the todo has moved and holds its Resolution, the rename is committed, and the planning gates pass
  12 of 12.
- Nothing is owed to CI alone: `tests/funnel.rs` has no cfg gate.
</verification>

<success_criteria>
- A GOG Play whose playtime post fails logs one fixed warning and still writes the recent game, uploads the saves
  when cloud saves are on, and sends `done`. The Play answers `done`.
- The 59 golden funnel cases replay. The one changed outcome is a documented delta, and no recorded fixture is
  edited.
- The todo is in `.planning/todos/completed/` with a Resolution section.
</success_criteria>

<output>
Create `.planning/quick/261128-dta-fix-the-todo-at-planning-todos-pending-2026-11-28-rejected-g/261128-dta-SUMMARY.md` when done.
</output>
