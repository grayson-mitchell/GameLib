---
phase: quick-261128-dtb
plan: 01
type: execute
wave: 5
depends_on:
  - "261128-dt7"
  - "261128-dt8"
  - "261128-dt9"
  - "261128-dta"
files_modified:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/tests/funnel.rs
  - src-tauri/crates/gamelib-launch/tests/single_flight.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
  - src/frontend/state/libraryState.ts
  - src/frontend/state/__tests__/libraryState.test.ts
  - .planning/todos/pending/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md
  - .planning/todos/completed/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md
files_deleted:
  - .planning/todos/pending/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md
autonomous: true
requirements:
  - "quick:261128-dtb"

must_haves:
  truths:
    - "A launch whose game ends with `autoSyncSaves` on, the network up and the sidecar present sends, after the game, `syncing-saves` for the upload and then one `done`, with no `done` before the `syncing-saves`. For `funnel--saves-download-rejects-logs-and-goes-on` the frontend `gameStatusUpdate` statuses are exactly `syncing-saves`, `launching`, `launching`, `syncing-saves`, `done`, and the upload's `syncing-saves` follows the `rust` `info_recent_add` event directly"
    - "The launch still ends with its one final `done` on every path, and the Play still answers as before (`{status: done}` for a game that launched). No other event of the funnel moves"
    - "The 7 recorded `golden/funnel` cases with the upload (`funnel--pairwise-02`, `-05`, `-07`, `-10`, `-13`, `-16` and `funnel--saves-download-rejects-logs-and-goes-on`) still replay inside `golden_funnel_compared_at_its_floor` (59 cases). The one removed event is the documented delta `save-upload-sends-no-first-done` in `golden/funnel/deltas.json`, applied and used. The other 52 cases replay unchanged"
    - "The one `golden/single_flight` launcher case with cloud saves (`...-online-with-autosyncsaves-the-save-upload-still-runs`) still replays inside `golden_single_flight_compared_at_its_floor` (24 cases), with the same `done` dropped and the delta named in `single_flight.rs`'s module doc. `golden/single_flight/deltas.json` stays `{}`. No recorded `expected/`, `cases.json` or `MANIFEST.json` byte changes in either golden"
    - "The renderer shows the upload. `handleGameStatus` lets `syncing-saves` replace a game's current entry, so `playing` -> `syncing-saves` -> `done` reads as Playing, then Syncing Saves (Play disabled, no Stop button), then the entry is removed with one background refresh. Before this, a `syncing-saves` after `playing` was dropped: it reached the renderer only because the funnel's first `done` had removed the entry"
    - "The todo has moved from `.planning/todos/pending/` to `.planning/todos/completed/` by `git mv`, and gained a `## Resolution (quick 261128-dtb, 2026-11-28)` section"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      provides: "The upload block of the tail opens with the `syncing-saves` send, with no `done` before it. The comment above the block and the module doc's cloud-saves wording say so"
      contains: "quick 261128-dtb"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
      provides: "The `save-upload-sends-no-first-done` delta: why the replay drops the `done` right before the upload's `syncing-saves` from the 7 recorded upload cases, and the single_flight case"
      contains: "save-upload-sends-no-first-done"
    - path: src-tauri/crates/gamelib-launch/tests/funnel.rs
      provides: "`is_status`, the final drop pass in `expected_events`, the module-doc bullet, and the test `a_cloud_saves_upload_sends_syncing_saves_without_a_done_first`"
      contains: "a_cloud_saves_upload_sends_syncing_saves_without_a_done_first"
    - path: src-tauri/crates/gamelib-launch/tests/single_flight.rs
      provides: "The same drop in its `expected_events`, and the module-doc bullet naming the funnel's delta"
      contains: "save-upload-sends-no-first-done"
    - path: src/frontend/state/libraryState.ts
      provides: "`syncing-saves` in `handleGameStatus`'s list of statuses that replace the current entry, with a comment"
      contains: "261128-dtb"
    - path: src/frontend/state/__tests__/libraryState.test.ts
      provides: "One hot-path test: playing -> syncing-saves -> done"
      contains: "261128-dtb"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      to: src/frontend/state/libraryState.ts
      via: "lead tail: recent_add -> (auto_sync_saves && online && !sidecar_lost) send_status(syncing-saves) -> sync_saves(SkipDownload) -> send_status(done); the emitter's gameStatusUpdate -> window.api.handleGameStatus -> useLibraryState.handleGameStatus replaces `playing` with `syncing-saves`, then removes the entry on `done`"
      pattern: "'syncing-saves'"
    - from: src-tauri/crates/gamelib-launch/tests/funnel.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json
      via: "expected_events notes `save-upload-sends-no-first-done` when it drops a `done` followed by `syncing-saves`; golden_funnel_compared_at_its_floor requires every applied delta documented and every documented delta applied"
      pattern: "save-upload-sends-no-first-done"
---

<objective>
After a game ends with cloud saves on, the funnel announces the save upload with `syncing-saves` alone and ends with
its one `done`. It no longer sends `done`, then `syncing-saves`, then `done` again. The renderer shows the upload as
Syncing Saves instead of a game that finished and then turned busy again. Then close the todo.

What the code does today (measured at `a832fa684`, `src-tauri/crates/gamelib-launch/src/funnel/run.rs`). dt7 to dta
will have shifted the line numbers, so find each spot by its text.
- The upload block of the tail (753-773) is guarded by `auto_sync_saves && ctx.engine.is_online() && !sidecar_lost`.
  It runs after `recent_add` and sends `done` (754), then `syncing-saves` (755), then the `Uploading saves for
  {title}` line, `sync_saves(SkipDownload)` and `saves_line`. The final `done` (775) follows the block.
- That copies the TS: `git show 6a42fbb6e~1:src/backend/launcher.ts` sends `done` at 425, `syncing-saves` at 431 and
  the final `done` at 449.
- `send_status` only emits `gameStatusUpdate` through `ctx.engine.emitter` (125-130). No Rust code keys on a `done`.
  Only `run.rs` sends `syncing-saves` (grep over `src`, `src-tauri`, `meta`).
- The module doc's first paragraph (line 10) names "the cloud-saves download and upload". dt7 to dta edit lines 20-24
  only.

Why the renderer has to change too (measured, `src/frontend/state/libraryState.ts` 285-394):
- `handleGameStatus` appends a status for an app that has no entry.
- For an app with an entry it filters the entry out. Then it pushes the new status only when the status is in its
  list (`installing` ... `queued`, 339-353), or removes the entry on `done`/`error`.
- `syncing-saves` is not in that list. So `playing` -> `syncing-saves` calls no `set`, and the card stays on
  Playing, with its Stop button, until the final `done`.
- The first `done` is what made the upload visible: it removed the entry, so `syncing-saves` came in through the
  no-entry path. Upstream Heroic has the same list, so the first `done` was load-bearing there too.
- So dropping the first `done` without the renderer change trades "finished, then busy again" for "still playing
  through the upload". The todo's own Problem is what the renderer sees, so this plan changes both ends.
- Adding `syncing-saves` changes nothing for today's sequence: after the first `done` the app has no entry, and the
  no-entry path appends it either way. The download before launch also comes in on the no-entry path.
- Other renderer readers already treat `syncing-saves` as a busy state: GameCard disables Play for it,
  `classifySleepAssertionKind` classes it `system`, and `releasesPlayClicked` leaves it alone.

Golden facts (read, never edited). Measured at `a832fa684` with the `bus` events dropped:
- 7 of the 59 `golden/funnel` cases have a frontend `gameStatusUpdate` `done` immediately followed by a frontend
  `gameStatusUpdate` `syncing-saves`. They are `funnel--pairwise-02`, `-05`, `-07`, `-10`, `-13`, `-16` and
  `funnel--saves-download-rejects-logs-and-goes-on` (the todo's `found_by` case). Each has exactly one such pair, and
  their frontend statuses are `syncing-saves, launching, launching, done, syncing-saves, done`.
- No other case has that pair. The `playAgain` cases have no saves, and a second Play's first event is its
  `Launching` line, never a status.
- `funnel--saves-download-rejects-logs-and-goes-on`: legendary `alpha`, linux, native, online,
  `autoSyncSaves: true`, `syncSaves.rejects`. Its tail after the game: `info_recent_add` (reply null), `done`,
  `syncing-saves`, `Uploading saves for Alpha`, the `syncSaves` hook (`--skip-download`), the manager's error line,
  `done`. Its `result.json` is `{plays: [{status: done}]}`.
- `golden/single_flight` replays launcher cases through `run_launch` too. One of its 24 cases,
  `launcher_launchSingleFlight--launcheventcallback-single-flight-wr-03-cr-41-a-rejected-recent-games-write-still-finishes-the-launch-cr-41-online-with-autosyncsaves-the-save-upload-still-runs`,
  records `done` (raw index 24), a `bus` event, then `syncing-saves` (26). Its replay (`tests/single_flight.rs`
  `expected_events`) uses the key `event`, not `kind`. Its `deltas.json` is `{}`, and its module doc copies the
  funnel's deltas by name. None of dt7 to dta touch `single_flight.rs`; without the drop there, `single_flight` goes
  red.

So, as dt8, dt9, dta and quick 261128-a20 did, the change is one delta in `golden/funnel/deltas.json`, and both
replays drop the one event. No recorded file is edited.

Built on dt7 to dta (all run first, on the same files):
- dt7 adds `case_named(id)`.
- dt8, dt9 and dta add their reshapes to `expected_events` and `expected_plays`, and their deltas and doc bullets.
- dta's non-golden test `a_rejected_gog_playtime_post_still_uploads_the_saves` compares `funnel--pairwise-05`'s
  upload tail read through `expected_events`. dta's plan says "dtb ... its delta reaches this test with no second
  edit". This plan's drop pass in `expected_events` is that delta, so that test goes red at RED and green at GREEN.
- This plan reuses `case_named` and redefines nothing.

Task order: the funnel task leads as the tracer (the one path, the end of a cloud-saves launch, through the funnel
and its emitter, compared against both goldens). The renderer task follows at once. The batch pushes nothing between
the two commits.

Purpose: a game that ends into a save upload reads Playing, then Syncing Saves, then idle. It no longer goes idle,
then busy again, and the card shows no Stop button for a game that has already exited.
Output: the funnel fix with its golden delta and both replay drops, plus one test (commit 1). The renderer change
plus one test (commit 2). Then the todo is closed (commit 3).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md
@.planning/quick/261128-dt7-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-win/261128-dt7-PLAN.md
@.planning/quick/261128-dta-fix-the-todo-at-planning-todos-pending-2026-11-28-rejected-g/261128-dta-PLAN.md
@src-tauri/crates/gamelib-launch/src/funnel/run.rs
@src-tauri/crates/gamelib-launch/tests/funnel.rs
@src/frontend/state/libraryState.ts

Host and tree facts (encode, do not rediscover):
- Windows host, Git Bash, sequential on `main`, no worktree. dt7, dt8, dt9 and dta have landed before this runs. dtc
  to dth follow on this checkout, and another session may commit at the same time.
- The tree holds unrelated untracked files (`.planning/debug/*`, `.planning/quick-batches/`, other quick dirs,
  another pending todo). Stage and commit explicit paths only. Never `git add -A`, `git add .` or `git commit -a`.
  Commit with the paths as a pathspec (`git commit -m ... -- <paths>`).
- Never `git checkout -- <file>`: the husky post-checkout hook runs `pnpm i`. To revert a file use
  `git show HEAD:<path> > <path>`.
- `python3` on this host is the Microsoft Store stub. Use `python -I` (or `node -e`).
- `tests/funnel.rs` and `tests/single_flight.rs` have no cfg gate and run here. Nothing in this plan is owed to CI
  alone.
- The three frontend suites named below are green on this host (87 passed at `a832fa684`). They are not among the
  Windows-local jest failures.
- Rust shutdown contract: no new spawn, task, timer or exit work. The fix removes one emit.
- Later siblings edit the same tail: dtc the play-time start and writes, dth the `session.quit_killed()` branch. Touch
  only the upload block, the comment above it and the module doc's cloud-saves wording.

Measured at `a832fa684` (before dt7):
- `--test funnel` 5 passed, `--lib funnel::` 22, `--test single_flight` 13.
- clippy (`+1.99.1`, `-D warnings`) exit 0, `cargo fmt --check` exit 0, `pnpm -s planning-gates` 12/12.
- Once they land, dt7 expects `--test funnel` 8, dt8 9, dt9 10 and dta 12. None of them changes `single_flight`'s 13.
- `npx jest --runTestsByPath src/frontend/state/__tests__/libraryState.test.ts`: 51 passed (14 in the
  `handleGameStatus (hot path)` describe).
- `GlobalStateSleepAssertionClassification.test.ts` plus `playClickedLatch.test.ts`: 36 passed.
- `npx eslint --max-warnings 10` over `libraryState.ts` and its test: exit 0 (0 errors, 10 warnings).
- `pnpm -s codecheck`: exit 0.
- Measure the Rust counts again before editing (PRE below) and record them in SUMMARY.

Prettier facts (`npx prettier --file-info`, measured at `a832fa684` for this plan):
- `run.rs`, `tests/funnel.rs` and `tests/single_flight.rs` report `{"ignored":false,"inferredParser":null}`. There
  is no parser for `.rs`, and `--check` would exit 2. `cargo fmt --check` is their formatter check.
- `golden/funnel/deltas.json`, the pending todo path and the completed todo path report
  `{"ignored":true,"inferredParser":null}`.
- `src/frontend/state/libraryState.ts` and `src/frontend/state/__tests__/libraryState.test.ts` report
  `{"ignored":false,"inferredParser":"typescript"}`. `npx prettier --check` over the two exits 0 at HEAD, so Task 2
  carries it.

Source coverage:

| Source | Item | Covered by |
|--------|------|------------|
| GOAL (todo Problem) | After the game, with `autoSyncSaves` on and online, the funnel sends `done`, `syncing-saves`, `done` | Task 1 (the first `done` removed; the new test pins the five statuses) |
| GOAL (todo Problem) | The renderer sees the game finished and then busy again | Task 1 (no `done` before the upload) and Task 2 (the renderer shows `syncing-saves` after `playing` instead of dropping it) |
| GOAL (todo Problem) | Copied as recorded (`funnel/run.rs`, the upload block) | Task 1 (the upload block and its comment) |
| GOAL (todo Fix) | Send `syncing-saves` for the upload without the first `done` | Task 1 |
| GOAL (todo `files:`) | `launcher.ts`, `playtime.rs` | Task 3 Resolution: `launcher.ts` deleted in `6a42fbb6e`. `playtime.rs` needs no change, because it emits only `runsForMeChanged` and never a game status |
| GOAL (todo `found_by`) | case `funnel--saves-download-rejects-logs-and-goes-on` | Task 1 (delta `save-upload-sends-no-first-done`, the drop pass, the named test) |
| RESEARCH (measured here) | The `single_flight` golden records the same `done` | Task 1 (the drop pass in `single_flight.rs`, the module-doc bullet) |
| RESEARCH (measured here) | The renderer drops a `syncing-saves` that follows `playing` | Task 2 |
| CONTEXT (planner brief) | Golden-delta convention, reuse earlier helpers | Task 1 (new delta, no recorded file edited, `case_named` reused) |
| CONTEXT (planner brief) | Move the todo to `completed/` | Task 3 (`git mv` plus `## Resolution`) |
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The save upload is announced with syncing-saves alone, recorded as a golden delta in both replays</name>
  <files>src-tauri/crates/gamelib-launch/src/funnel/run.rs, src-tauri/crates/gamelib-launch/tests/funnel.rs, src-tauri/crates/gamelib-launch/tests/single_flight.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json</files>
  <precondition>dta has landed: `grep -c 'gog-playtime-failure-runs-the-tail' src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json` is 1 and `grep -c 'fn case_named(' src-tauri/crates/gamelib-launch/tests/funnel.rs` is 1; halt if not.</precondition>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs:
      - the module doc's first paragraph (lines 9-18 at `a832fa684`);
      - `send_status`;
      - the tail from `recent_add(ctx, steps, runner, &app_name, &title);` (the one after the GOG block) to the final `done` send and the `cli_no_gui` exit.
    - src-tauri/crates/gamelib-launch/tests/funnel.rs:
      - the module doc's deltas list, with dt8's, dt9's and dta's bullets;
      - dt7's `case_named`;
      - `expected_events` as dt8, dt9 and dta left it (where it returns);
      - `expected_plays`;
      - dta's test `a_rejected_gog_playtime_post_still_uploads_the_saves` (read only, its tail is read through `expected_events`).
    - src-tauri/crates/gamelib-launch/tests/single_flight.rs lines 1-31 (the module doc and its deltas list) and `expected_events` (525-557 at `a832fa684`).
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json (10 keys after dta, one line each).
    - The golden files, read only:
      - `golden/funnel/expected/funnel--saves-download-rejects-logs-and-goes-on/{events,result}.json` and the case in `cases.json`;
      - the single_flight case's `events.json` (the id containing `online-with-autosyncsaves-the-save-upload-still-runs`).
  </read_first>
  <behavior>
    New test `a_cloud_saves_upload_sends_syncing_saves_without_a_done_first` in `tests/funnel.rs`:
    - Setup: `id = "funnel--saves-download-rejects-logs-and-goes-on"`, `case = case_named(id)`, `used` its own.
    - Scenario guard: the scenario has `gameSettings.autoSyncSaves` true, `online` true and `hooks.launch.resolves`
      true. Each message names the key.
    - `got = replay(&case, &used)`.
    - Statuses: the `args[0].status` of every `frontend` `gameStatusUpdate` event in `got.events`, in order, equals
      exactly `["syncing-saves", "launching", "launching", "syncing-saves", "done"]`.
    - Recorded: the same list read from the case's raw `events.json` (bus events skipped) equals
      `["syncing-saves", "launching", "launching", "done", "syncing-saves", "done"]`. So the delta is exactly the one
      removal.
    - Place: the event right before the upload's `syncing-saves` (the second one) in `got.events` is the `rust`
      `info_recent_add` event, and the `log` `Uploading saves for Alpha` follows it.
    - Whole transcript: `got.events` equals `expected_events(id, &used)`, and `got.plays` equals exactly
      `[{"status": "done"}]` (not passed through `got_plays`).

    Guards that stay green:
    - `golden_funnel_compared_at_its_floor` keeps comparing 59 cases. `save-upload-sends-no-first-done` is now
      applied to the 7 upload cases and documented.
    - `golden_single_flight_compared_at_its_floor` keeps comparing 24 cases, with the same event dropped from its one
      cloud-saves case.

    RED and GREEN:
    - RED: at the code of HEAD (dta landed), add only the tests, both drop passes, both doc bullets and the delta.
      Then four tests fail. In `--test funnel`: the new test, `golden_funnel_compared_at_its_floor` and dta's
      `a_rejected_gog_playtime_post_still_uploads_the_saves` (got still has the first `done`). In
      `--test single_flight`: `golden_single_flight_compared_at_its_floor`. Every other test passes.
    - GREEN: `--test funnel` is PRE + 1 passed, 0 failed. `--test single_flight` and `--lib funnel::` keep their PRE
      counts.
  </behavior>
  <action>
    Measure PRE first. Run `--test funnel`, `--lib funnel::` and `--test single_flight`, and record the three passed
    counts in SUMMARY (expected 12, 22 and 13 after dta).

    Then RED. Write `deltas.json`, the two test files' changes and the new test, and run `--test funnel` and
    `--test single_flight`. Record in SUMMARY which tests fail (the four named in `<behavior>`) and that the rest
    pass. Then change `run.rs`.

    `tests/fixtures/golden/funnel/deltas.json`:
    - Add one key, `save-upload-sends-no-first-done`. Keep the file valid JSON with one key per line, as the existing
      keys are. Write the prose in the shape of dt9's and dta's deltas:
      - What Rust does (quick 261128-dtb): after the game, the save upload is announced with `syncing-saves` alone.
        Rust sends no `done` before it, and the `done` after the upload is the launch's one `done`.
      - What the TS did: it sent `done`, then `syncing-saves`, then `done` again, so the renderer saw the game
        finished and then busy again. The first `done` was also what let the renderer show the upload at all. Its
        status handler drops a `syncing-saves` that follows a game it still shows, and the same quick changed that
        handler.
      - The cases: the replay drops the frontend `done` that sits right before the upload's `syncing-saves` from the
        seven recorded cases with cloud saves on and online. Name them: `funnel--pairwise-02`, `-05`, `-07`, `-10`,
        `-13`, `-16` and `funnel--saves-download-rejects-logs-and-goes-on`. It compares every other event as
        recorded. The single_flight replay drops the same event from its one launcher case with cloud saves.
      - Why it is never re-recorded: `launcher.ts` was deleted in 88.3-17, so this delta is the cases' record.
    - Edit no other fixture. That means not `cases.json`, not `MANIFEST.json`, not any `expected/` file, and not
      `golden/single_flight/deltas.json`, which stays `{}`: its module doc says so and copies the funnel's deltas by
      name.

    `tests/funnel.rs`:
    - Add `fn is_status(event: &Value, status: &str) -> bool`. It holds for a `frontend` event on channel
      `gameStatusUpdate` whose `args[0].status` equals `status`.
    - In `expected_events`, add one final pass right before the list is returned, after dt8's, dt9's and dta's
      reshapes. It drops every event that `is_status(.., "done")` when the next event in the list
      `is_status(.., "syncing-saves")`, and notes `save-upload-sends-no-first-done` for each drop.
      - It is the last pass so that it also sees tails borrowed from a sibling case. It is idempotent: a list
        borrowed through `expected_events` has already had it.
      - Do not change `expected_events`'s signature or the earlier reshapes.
    - Add the `#[test]` as `<behavior>` says, using `case_named`, `replay`, `expected_events` and `is_status`.
    - In the module doc's **Documented differences** list, add a bullet after dta's
      `gog-playtime-failure-runs-the-tail`. The bullet: `save-upload-sends-no-first-done`. Quick 261128-dtb made the
      funnel announce the save upload with `syncing-saves` alone, so the replay drops the `done` the TS sent right
      before it from the seven cases with the upload.
    - Do not change `FUNNEL_FLOOR`, `replay`, `replay_with`, `compare`, `got_plays`, or any earlier helper or test,
      dta's pairwise-05 test included.
    - If dta's pairwise-05 test still fails at GREEN, check where its expected tail comes from. If it reads it outside
      `expected_events`, route it through `expected_events`. That is the only edit to it allowed, and it goes in
      SUMMARY.

    `tests/single_flight.rs`:
    - In `expected_events`, after the existing `filter_map` (which drops `bus` and `openGameLog`), add the same drop
      in this file's vocabulary. Drop a `frontend` event (key `event`, not `kind`) on channel `gameStatusUpdate`
      with `args[0].status` `done` when the next kept event is the same shape with `syncing-saves`. This file keeps
      no used-set, so there is nothing to note.
    - In the module doc's **Documented differences** list, add a bullet after `recent-game-warning-text`:
      `save-upload-sends-no-first-done` (the funnel's `deltas.json`, quick 261128-dtb). The funnel announces the save
      upload with `syncing-saves` alone, so the `done` right before it is dropped from the one launcher case with
      cloud saves.
    - Do not change `SINGLE_FLIGHT_FLOOR`, `replay`, `to_driver_vocabulary` or any test.

    `run.rs`:
    - In the upload block of the tail (guarded by `auto_sync_saves && ctx.engine.is_online() && !sidecar_lost`),
      delete the `done` send at the top of the block. The block then opens with its `syncing-saves` send.
    - Nothing else moves. The `Uploading saves` line, `sync_saves(SkipDownload)`, `saves_line`, the final `done` send
      after the block and the `cli_no_gui` exit stay as they are, in their order.
    - Add a comment above the block. The upload is announced with `syncing-saves` alone (quick 261128-dtb). The TS
      sent `done` first, so the renderer saw the game finish and then turn busy again (D-20, recorded by 88.3-05).
      The `done` after the block is the launch's last status either way. Write the status names in backticks and do
      not quote a `send_status` call.
    - In the module doc's first paragraph, change "the cloud-saves download and upload" to say the upload is
      announced by `syncing-saves` alone, with no `done` before it (quick 261128-dtb). Leave the rejection paragraph
      (lines 20-24, as dt7 to dta left it) alone.
    - Leave the download block before the launch, the GOG block, `recent_add`, the quit-killed branch and
      `playtime.rs` untouched. They belong to earlier and later siblings.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch` before the checks.

    If a replay disagrees with its golden on any event other than the dropped `done`, stop and report the difference
    in SUMMARY. Do not edit a recorded fixture to make it pass.

    Commit once, staging only the four paths:
    - `git add` the four paths.
    - `git commit -m "fix(quick-261128-dtb): the save upload after a game is announced with syncing-saves alone, no done before it, recorded in golden/funnel/deltas.json" -m "<body>" -- <the four paths>`.
    - The body has three bullets:
      - funnel: the upload block no longer sends `done` before `syncing-saves`, and the launch's one `done` follows
        the upload;
      - golden: `deltas.json` records `save-upload-sends-no-first-done`. The funnel replay drops that `done` from the
        seven upload cases, and the single_flight replay drops it from its one. Recorded fixtures are untouched;
      - test: `a_cloud_saves_upload_sends_syncing_saves_without_a_done_first` pins the five statuses on
        `funnel--saves-download-rejects-logs-and-goes-on`.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test funnel   # passed count, 0 failed [PRE=12 after dta, measured first EXPECT==PRE+1 GUARD MUTATION: put the done send back at the top of the upload block (the new test, golden_funnel_compared_at_its_floor and dta's pairwise-05 test fail)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight   # passed count, 0 failed [PRE=13 EXPECT==PRE GUARD MUTATION: delete the drop pass in single_flight.rs (golden_single_flight_compared_at_its_floor fails on the autosyncsaves case)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib funnel::   # passed count, 0 failed [PRE=22 EXPECT==PRE]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>grep -B1 'send_status(ctx, &app_name, runner, "syncing-saves")' src-tauri/crates/gamelib-launch/src/funnel/run.rs | grep -v '^[[:space:]]*//' | grep -c 'send_status(ctx, &app_name, runner, "done")'   # code lines sending done right before a syncing-saves; comments excluded [HEAD=1 EXPECT==0 @a832fa684 GUARD MUTATION: restore the send]</automated>
    <automated>grep -c 'send_status(ctx, &app_name, runner, "syncing-saves")' src-tauri/crates/gamelib-launch/src/funnel/run.rs   # the download and the upload still announce themselves [HEAD=2 EXPECT==2 @a832fa684]</automated>
    <automated>node -e "const d=JSON.parse(require('fs').readFileSync('src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json','utf8'));const s=JSON.parse(require('fs').readFileSync('src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json','utf8'));console.log(Object.keys(d).length, typeof d['save-upload-sends-no-first-done'], typeof d['gog-playtime-failure-runs-the-tail'], Object.keys(s).length)"   # valid JSON, key count, the new key, dta's, and single_flight's still empty [PRE=10 undefined string 0 after dta EXPECT==11 string string 0]</automated>
    <automated>test "$(git diff --name-only a832fa684 -- src-tauri/crates/gamelib-launch/tests/fixtures)" = "src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json" && test -z "$(git ls-files --others --exclude-standard src-tauri/crates/gamelib-launch/tests/fixtures)"   # exit status: golden/funnel/deltas.json is the only fixture changed since the batch base, nothing added [PRE=0 after dta EXPECT==0 GUARD MUTATION: add the delta to golden/single_flight/deltas.json]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/funnel/run.rs src-tauri/crates/gamelib-launch/tests/funnel.rs src-tauri/crates/gamelib-launch/tests/single_flight.rs src-tauri/crates/gamelib-launch/tests/fixtures/golden/funnel/deltas.json; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (three .rs files with no parser, deltas.json ignored), so no npx prettier --check is written; cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @a832fa684 GUARD MUTATION: add src/frontend/state/libraryState.ts to the list]</automated>
  </verify>
  <done>
    - After a game with cloud saves on and online, the funnel sends `syncing-saves` for the upload and then its one
      `done`, with no `done` before the upload. The Play answers as before.
    - The 59 funnel cases and the 24 single_flight cases replay. `save-upload-sends-no-first-done` is documented,
      applied to the 7 funnel upload cases and dropped the same way from the one single_flight case. No recorded
      fixture is edited, and `golden/single_flight/deltas.json` stays `{}`.
    - `--test funnel` is PRE+1 passed. `--test single_flight`, `--lib funnel::`, clippy and rustfmt are unchanged.
    - PRE and RED (the four tests failing, the rest passing) are recorded in SUMMARY. One commit holds exactly the
      four paths.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The renderer shows the save upload after a game: syncing-saves replaces playing</name>
  <files>src/frontend/state/libraryState.ts, src/frontend/state/__tests__/libraryState.test.ts</files>
  <read_first>
    - src/frontend/state/libraryState.ts lines 285-394 (`handleGameStatus`: the no-entry append, the unchanged early return, the replace list at 339-353, the `done`/`error` removal and refresh).
    - src/frontend/state/__tests__/libraryState.test.ts lines 605-713 (the `handleGameStatus (hot path)` describe: `push`, `refreshCalls`, the `replaces an entry` and `removes the entry on done` tests, the shape to copy).
    - src/frontend/state/sleepAssertion.ts lines 27-62 (`classifySleepAssertionKind`, read only: `playing` is `display`, `syncing-saves` is `system`).
  </read_first>
  <behavior>
    New test in the `libraryState handleGameStatus (hot path)` describe of `libraryState.test.ts`, named
    `a game that ends into its save upload shows syncing-saves, then leaves on done (quick 261128-dtb)`:
    - `await push({ appName: 'a', status: 'playing' })`.
    - `await push({ appName: 'a', status: 'syncing-saves' })`. Then `libraryStatus` maps to
      `[['a', 'syncing-saves']]`, and `refreshCalls` is `[]`.
    - `await push({ appName: 'a', status: 'done' })`. Then `libraryStatus` is `[]`, and `refreshCalls` equals
      `[{ runInBackground: true, library: 'legendary', origin: 'game-status' }]` (one refresh).
    - RED at HEAD: after the `syncing-saves` push the entry is still `playing`, so the first expectation fails.
    - GREEN: `libraryState.test.ts` is 52 passed (51 at HEAD), and the sleep-assertion and play-latch suites keep 36.
  </behavior>
  <action>
    RED first:
    - Add the test, run `npx jest --runTestsByPath src/frontend/state/__tests__/libraryState.test.ts`, and record in
      SUMMARY that only the new test fails (51 passing).
    - Then change `libraryState.ts`.

    `libraryState.ts`:
    - In `handleGameStatus`, add `'syncing-saves'` to the list of statuses that replace the current entry. That is
      the array under the comment `in these cases we just add the new status`. Put it after `'launching'`.
    - Add a short comment line above the array. A game that ends into its save upload goes `playing` ->
      `syncing-saves` -> `done`. The funnel no longer sends a `done` between the first two (quick 261128-dtb), so
      `syncing-saves` has to replace the entry. Before, the `done` had removed the entry first.
    - Change nothing else in `handleGameStatus`. The no-entry append, the unchanged early return, the `done`/`error`
      removal, the update-check branch and the `useBottleLaunchWaiting` clear stay as they are.
    - No other renderer file changes. GameCard already disables Play for `syncing-saves`.
      `classifySleepAssertionKind` already classes it `system`. `releasesPlayClicked` already leaves it alone.

    `libraryState.test.ts`: add the one test as `<behavior>` says, using the describe's `push`, `lib` and
    `refreshCalls`. Change no other test.

    Run `npx prettier --write src/frontend/state/libraryState.ts src/frontend/state/__tests__/libraryState.test.ts`
    before the checks.

    Commit once, staging only the two paths:
    - `git add` the two paths.
    - `git commit -m "fix(quick-261128-dtb): the renderer shows a game's save upload, syncing-saves replaces playing now that no done comes between them" -m "<body>" -- <the two paths>`.
    - The body has two bullets: `handleGameStatus` lets `syncing-saves` replace the entry, and why (the first `done`
      used to clear it); the hot-path test pins playing -> syncing-saves -> done with one refresh.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>npx jest --runTestsByPath src/frontend/state/__tests__/libraryState.test.ts   # Tests: passed count, 0 failed [HEAD=51 EXPECT==52 @a832fa684 GUARD MUTATION: take 'syncing-saves' out of the list (the new test fails)]</automated>
    <automated>npx jest --runTestsByPath src/frontend/state/__tests__/GlobalStateSleepAssertionClassification.test.ts src/frontend/screens/Game/GamePage/__tests__/playClickedLatch.test.ts   # Tests: passed count, 0 failed: the other two readers of syncing-saves are unchanged [HEAD=36 EXPECT==36 @a832fa684]</automated>
    <automated>npx prettier --check src/frontend/state/libraryState.ts src/frontend/state/__tests__/libraryState.test.ts   # exit status; both paths report "ignored":false with the typescript parser, so this check is real [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>npx eslint --max-warnings 10 src/frontend/state/libraryState.ts src/frontend/state/__tests__/libraryState.test.ts   # exit status: no error and no new warning [HEAD=0 (0 errors, 10 warnings) EXPECT==0 @a832fa684]</automated>
    <automated>pnpm -s codecheck   # exit status: the tsc pass over src and meta [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>grep -c "'syncing-saves'" src/frontend/state/libraryState.ts   # the status in the replace list [HEAD=0 EXPECT==1 @a832fa684]</automated>
  </verify>
  <done>
    - `playing` -> `syncing-saves` -> `done` reads in the renderer as Playing, then Syncing Saves, then no entry,
      with one background refresh.
    - `libraryState.test.ts` 52 passed, the other two suites 36. Prettier, ESLint (no new warning) and codecheck are
      clean.
    - RED (the new test failing, 51 passing) is recorded in SUMMARY. One commit holds exactly the two paths.
  </done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with its Resolution, refresh the graph</name>
  <files>.planning/todos/completed/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md (21 lines)
    - .planning/todos/completed/2026-11-28-rejected-gog-playtime-post-rejects-the-whole-launch.md, its `## Resolution` section only. That is dta's, the sibling shape: a `## Resolution (quick <id>, <date>)` heading, then bold-lead paragraphs in plain prose.
  </read_first>
  <action>
    - Run `git mv .planning/todos/pending/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md .planning/todos/completed/`.
      Use `git mv`, not a copy and a delete.
    - Leave the frontmatter alone. `completed/` is exempt from the todo gate, and the three triage keys are already
      present.
    - Append `## Resolution (quick 261128-dtb, 2026-11-28)`, in the plain prose of the sibling completed todos.
      Cover:
      - **Cause.** The upload block of the tail of `lead` in `funnel/run.rs` sent `done`, then `syncing-saves`, as
        the TS did (`launcher.ts` 425 and 431 before 88.3-17). The final `done` followed the upload.
      - **Change.**
        - The upload block now opens with `syncing-saves`, and the launch's one `done` follows the upload.
        - The renderer's `handleGameStatus` now lets `syncing-saves` replace a game's entry. Say why: the first
          `done` was what let the renderer show the upload. Without the `done`, a `syncing-saves` after `playing`
          was dropped, and the card would have stayed on Playing, Stop button included, until the end.
      - **Golden.**
        - `golden/funnel/deltas.json` now records `save-upload-sends-no-first-done`.
        - The funnel replay drops that one `done` from the seven recorded upload cases (name them). The
          single_flight replay drops it from its one cloud-saves launcher case, and its module doc names the delta.
          No recorded file is edited.
        - `a_cloud_saves_upload_sends_syncing_saves_without_a_done_first` pins the five statuses on
          `funnel--saves-download-rejects-logs-and-goes-on`.
        - The renderer's hot-path test pins playing -> syncing-saves -> done.
      - **TS side and `files:`.**
        - `src/backend/launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`), so nothing on the backend TS side changes.
        - `playtime.rs` needed no change: it emits only `runsForMeChanged`, never a game status.
      - **Verified.** The counts from Task 1 (`--test funnel` PRE+1, `single_flight`, `--lib funnel::`, clippy and
        rustfmt clean) and from Task 2 (`libraryState.test.ts` 52, the other two suites 36, prettier, ESLint and
        codecheck clean). Add the two commit shas.
    - Name no user path.
    - Run `graphify update .` (CLAUDE.md: after modifying code). `graphify-out/` is gitignored, so nothing from it is
      staged.
    - Commit only the rename:
      `git commit -m "docs(quick-261128-dtb): close the done in the middle of a cloud-saves launch todo" -m "<one line>" -- .planning/todos/pending/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md .planning/todos/completed/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md`.
      End the message with the Co-Authored-By trailer from the session's attribution reminder.
    - Leave PLAN, SUMMARY and STATE to the quick workflow's own docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md && test ! -e .planning/todos/pending/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md   # exit status [HEAD=1 EXPECT==0 @a832fa684]</automated>
    <automated>grep -c '^## Resolution (quick 261128-dtb, 2026-11-28)$' .planning/todos/completed/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md   # the file is absent at HEAD [HEAD=error:2 EXPECT==1 @a832fa684]</automated>
    <automated>grep -c 'save-upload-sends-no-first-done\|handleGameStatus\|single_flight\|6a42fbb6e' .planning/todos/completed/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md   # the Resolution names the delta, the renderer handler, the second golden and the TS deletion [HEAD=error:2 EXPECT>=4 @a832fa684]</automated>
    <automated>s=$(git log -1 --format=%s -- .planning/todos/completed/2026-11-28-launch-sends-done-in-the-middle-of-a-cloud-saves-launch.md) && printf '%s\n' "$s" | grep -c '^docs(quick-261128-dtb)'   # the rename is committed; git's status is captured before the grep [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>pnpm -s planning-gates   # gates passed of 12; the todo gate covers pending/ only [HEAD=12 EXPECT==12 @a832fa684]</automated>
    Formatter: the only path written is under `.planning/` and is prettier-ignored (`{"ignored":true,"inferredParser":null}`, measured on the pending and the completed path), so no `npx prettier --check` is written. It would be a green that proves nothing.
  </verify>
  <done>
    - The todo is in `.planning/todos/completed/`, moved by `git mv` with its history kept.
    - Its Resolution records the cause, the funnel and renderer changes and why both, the golden delta in both
      replays, both tests, the TS decision and the `files:` notes.
    - The rename is committed alone. Planning gates pass 12 of 12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| funnel -> renderer (`gameStatusUpdate`) | The status sequence the renderer turns into a card state and a sleep assertion |
| recorded golden -> replay | The 59 `golden/funnel` and 24 `golden/single_flight` cases are the only record of the deleted TS behaviour; one delta drops one event from 8 of them |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-dtb-01 | Tampering | renderer state during the upload: a card left on Playing with a Stop button for a game that has exited | low | mitigate | Task 2 lets `syncing-saves` replace the entry. The hot-path test asserts `playing` -> `syncing-saves` -> removed |
| T-dtb-02 | Denial of Service | the renderer's display-kind sleep assertion held through the upload | low | mitigate | With `syncing-saves` replacing `playing`, `classifySleepAssertionKind` moves the game from `display` to `system`, as the old `done` gap did. The suite that pins the classifier is in Task 2's verify, unchanged at 36 |
| T-dtb-03 | Tampering | the recorded goldens | medium | mitigate | Only `golden/funnel/deltas.json` changes, with a reason. A `git diff --name-only` gate proves no `expected/`, `cases.json`, `MANIFEST.json` or single_flight `deltas.json` byte moved. The funnel floor test proves the delta is applied and documented |
| T-dtb-04 | Information Disclosure | status payloads | low | accept | The change removes one payload. No field is added, and the payload stays `{appName, runner, status}` |
| T-dtb-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded, and neither `Cargo.lock` nor `pnpm-lock.yaml` is touched, so there is no legitimacy gate to run |
</threat_model>

<verification>
- Task 1's battery is green on this host:
  - `--test funnel` PRE+1 passed, the 59-case replay among them;
  - `--test single_flight` and `--lib funnel::` at their PRE counts;
  - clippy `-D warnings` and `cargo fmt --check` exit 0;
  - no code line sends `done` right before a `syncing-saves`, and both `syncing-saves` sends remain;
  - funnel `deltas.json` is valid with 11 keys, single_flight's is still `{}`, and funnel `deltas.json` is the only
    fixture changed since the batch base.
- Task 2's battery: `libraryState.test.ts` 52, the sleep-assertion and play-latch suites 36, and prettier, ESLint and
  codecheck clean.
- PRE and RED were observed before each implementation and are recorded in SUMMARY.
- Task 3's battery: the todo has moved and holds its Resolution, the rename is committed, and the planning gates pass
  12 of 12.
- Nothing is owed to CI alone.
</verification>

<success_criteria>
- A game that ends into its save upload sends `syncing-saves`, then one `done`. The renderer shows Playing, then
  Syncing Saves, then idle, never idle and then busy again.
- Both goldens replay. The one changed outcome is a documented delta, and no recorded fixture is edited.
- The todo is in `.planning/todos/completed/` with a Resolution section.
</success_criteria>

<output>
Create `.planning/quick/261128-dtb-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-sen/261128-dtb-SUMMARY.md` when done.
</output>
