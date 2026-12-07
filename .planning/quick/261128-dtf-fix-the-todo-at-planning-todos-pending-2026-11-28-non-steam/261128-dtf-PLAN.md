---
phase: quick-261128-dtf
plan: 01
type: execute
wave: 9
depends_on:
  - "261128-dt7"
  - "261128-dt8"
  - "261128-dt9"
  - "261128-dta"
  - "261128-dtb"
  - "261128-dtc"
  - "261128-dtd"
  - "261128-dte"
files_modified:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/runner/error_handler.rs
  - src-tauri/crates/gamelib-launch/tests/common/funnel_rig.rs
  - src-tauri/crates/gamelib-launch/tests/single_flight.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json
  - .planning/todos/pending/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md
  - .planning/todos/completed/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md
files_deleted:
  - .planning/todos/pending/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md
autonomous: true
requirements:
  - "quick:261128-dtf"

must_haves:
  truths:
    - "A second Play of a non-Steam game that joins the launch in flight (`run_launch`, `Enter::Join`) shows the user the notice the Steam dispatch shows: one OS notification through `ctx.engine.ui.notify`. Its title is the manager's title for the game (`game_title`, falling back to the app name when the hook fails or answers an empty string). Its body is `gamelib:steam.bridge.alreadyLaunching`, default `This game is already starting. Wait for its window to open.`"
    - "The WR-03 line `Launch of <app> (<runner>) already in progress; joining it (WR-03)` is still written to `gamelib.log`, once, before the notice, with its text unchanged. The leader shows no notice, and a Play after the flight was given back leads with no notice"
    - "The notice never delays or strands the join. The joiner waits for the leader's result while it fetches the title, so a title hook that never answers still lets the joiner end with its leader's status. A leader that settles first ends the joiner with no notice. A context with no UI (the CLI, a headless run) joins silently as before and asks no title"
    - "All 24 `golden/single_flight` cases replay inside `golden_single_flight_compared_at_its_floor`. The launcher replay's context has a UI that writes to the tape. The one changed outcome is the documented delta `non-steam-join-shows-the-already-starting-notice` in `golden/single_flight/deltas.json`: one `notify` event right after the recorded WR-03 line of the two-concurrent-calls case. The other four launcher cases replay as recorded, so they prove no stray notice. The floor test's applied set equals the documented set (dte's pair-key delta and this one). No recorded `expected/`, `cases.json` or `MANIFEST.json` byte changes"
    - "The todo has moved from `.planning/todos/pending/` to `.planning/todos/completed/` by `git mv` and gained a `## Resolution (quick 261128-dtf, 2026-11-28)` section"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      provides: "The `Enter::Join` arm writes the WR-03 line, then races the join's wait against `notify_already_starting`. The two consts `ALREADY_STARTING_KEY` / `ALREADY_STARTING_DEFAULT` are the Steam dispatch's key and text. The module doc says a joiner is told (quick 261128-dtf)"
      contains: "gamelib:steam.bridge.alreadyLaunching"
    - path: src-tauri/crates/gamelib-launch/src/runner/error_handler.rs
      provides: "`title_for` is `pub(crate)`, the one `resolveTitleForGame` that the force-uninstall dialog and the join notice share"
      contains: "pub(crate) async fn title_for"
    - path: src-tauri/crates/gamelib-launch/tests/common/funnel_rig.rs
      provides: "`TapeUi`, an `EngineUi` that writes each call to the tape, and `FunnelRig::ctx_with`, which takes a closure over the `EngineCtx`. `ctx` delegates to it unchanged"
      contains: "impl EngineUi for TapeUi"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json
      provides: "The second delta `non-steam-join-shows-the-already-starting-notice`, next to dte's `flight-key-is-the-runner-and-app-name-pair`"
      contains: "non-steam-join-shows-the-already-starting-notice"
    - path: src-tauri/crates/gamelib-launch/tests/single_flight.rs
      provides: "`launcher_side` with `TapeUi`. `JOIN_NOTICE_DELTA`, `JOIN_CASE`, `ALREADY_STARTING_TEXT` and `join_notice_reshape` applied in the floor test. `GateHooks.title` (`TitleAnswer`). Three tests: `a_joiner_is_told_the_game_is_already_starting`, `a_joiner_whose_title_never_answers_still_ends_with_its_leader`, `the_single_flight_deltas_file_records_the_join_notice`"
      contains: "a_joiner_whose_title_never_answers_still_ends_with_its_leader"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      to: src-tauri/crates/gamelib-engine/src/sinks.rs
      via: "run_launch -> Enter::Join -> WR-03 line -> select!(join.wait, notify_already_starting) -> ctx.engine.ui (ShellEngineUi in production, engine_dispatch.rs) -> notify(title, body) -> OS notification"
      pattern: "notify_already_starting"
    - from: src-tauri/crates/gamelib-launch/src/funnel/run.rs
      to: src-tauri/crates/gamelib-launch/src/runner/error_handler.rs
      via: "notify_already_starting -> title_for(ctx, runner, app_name) -> hooks.game_title, app name on error or empty"
      pattern: "title_for"
    - from: src-tauri/crates/gamelib-launch/tests/single_flight.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json
      via: "golden_single_flight_compared_at_its_floor applies join_notice_reshape to each case's expected events, notes JOIN_NOTICE_DELTA when it inserts, and asserts the applied set equals deltas.json's keys"
      pattern: "JOIN_NOTICE_DELTA"
---

<objective>
Show the user the "already starting" notice when a second Play of a non-Steam game joins the launch in flight, the
same notice the Steam dispatch shows. Record the one golden case that captured the TS's silent join as a documented
delta. Then close the todo.

**Decision (the todo's Fix asks for it, left to the planner):** the non-Steam join notifies, with the same notice.
The todo's Problem is that a player who presses Play twice sees nothing for the whole flight, which reads as a dead
button. Its Fix says `LaunchFlights::enter` answers `Join` and leaves the notice to the caller, so the Rust funnel can
show the same notice at its join site. "Same" means:
- the same i18n key `gamelib:steam.bridge.alreadyLaunching` and default text (`launchDispatch.ts`
  `notifyAlreadyLaunching`, and `public/locales/en/gamelib.json` line 972);
- the same title shape, the manager's title for the game;
- the same channel, an OS notification with no window raise and no modal.

The key is reused, not copied under a new name, so the two launch paths can never drift in wording. The catalog and
the TS call stay untouched.

What the code does today (measured at `a832fa684`; dt7 to dte edit other parts of `run.rs` and `single_flight.rs`, so
find code by content, not line):
- `run_launch` in `src/funnel/run.rs` (lines 60-105): `Enter::Join(join)` writes the WR-03 info line through
  `ctx.log_sink.general` (66-77), then `join.wait(&ctx.engine.shutdown).await` (78). Nothing else happens, so the join
  is silent. No sibling of this batch touches this arm.
- `FlightJoin::wait(mut self, shutdown: &Shutdown)` in `flights.rs` (286) is an `async fn` that consumes the join.
- The notification seam is `ctx.engine.ui: Option<Arc<dyn EngineUi>>`, with `EngineUi::notify(&self, title, body)`
  in `gamelib-engine/src/sinks.rs`. Production: the launch ctx (`src-tauri/src/launch_dispatch.rs` `install`) shares
  the engine ctx built `.with_ui(..)` at `engine_dispatch.rs:328`. Its `ShellEngineUi::notify` is the OS
  notification. The precedent call is `prepare/epic.rs` `notify` (250-269): `let Some(ui) = &ctx.engine.ui else
  return`, `ctx.engine.i18n.t(key, default, &Map::new())`, `ui.notify(&title, &body)`.
- `runner/error_handler.rs` `title_for` (lines 21-31, private `async fn`) is `resolveTitleForGame`: no hooks, a hook
  error or an empty title all answer the app name.
- `gamelib_i18n::Catalog::t` splits `ns:key`, so `gamelib:steam.bridge.alreadyLaunching` resolves in the `gamelib`
  namespace it loads.

The golden (`tests/fixtures/golden/single_flight`, recorded by 88.3-02 from the TS, read and never edited):
- 5 of its 24 cases are `kind: launcher` and replay through `run_launch` (`Driver::call`, `RunnerName::Legendary`).
  `launcher_side` builds their ctx with `rig.ctx(..)`, whose `EngineCtx` has no UI, so a notice would be invisible
  to the replay today.
- Exactly one events file holds the WR-03 joiner line:
  `launcher_launchSingleFlight--launcheventcallback-single-flight-wr-03-runs-the-body-once-for-two-concurrent-calls-and-shares-the-result`,
  raw index 12 `{"event":"log","level":"info","prefix":"Backend","text":"Launch of Quail (legendary) already in
  progress; joining it (WR-03)"}`. Index 11 before it is `step call b Quail`, and index 13 after it is
  `step finish launch 0 value true`. Its `result.json` is unchanged by this plan (both callers receive `done`).
- The other four launcher cases are: release-after-settle, a different appName, and the two CR-41 cases. None joins,
  so each must show no notice.
- `GateHooks::game_title` (single_flight.rs line 121) answers the app name at once, so the replayed title is `Quail`.
- The rig's catalog is `Catalog::default()`, so the replayed body is the default text, which is identical to the en
  catalog's.
- dte (runs just before this) makes `golden/single_flight/deltas.json` hold one key,
  `flight-key-is-the-runner-and-app-name-pair`. It adds `PAIR_KEY_DELTA`, `COLON_CASE`, `pair_key_callers` and
  `pair_key_reshape`. The floor test then asserts that the applied deltas equal `deltas.json`'s keys. dte's
  `the_single_flight_deltas_file_records_the_pair_key` asserts the keys are exactly `[PAIR_KEY_DELTA]`. This plan
  adds the second key, so that one assertion changes, and nothing else of dte's.

Purpose: a second Play of any game, from any entry point (tray recent games, a `gamelib://launch` deep link, a card
context menu), tells the player that their first Play is already under way, whichever store the game is from.
Output: the join notice and its golden delta, with three tests (one commit). Then the todo is closed (a second commit).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md
@.planning/quick/261128-dte-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-fli/261128-dte-PLAN.md
@src-tauri/crates/gamelib-launch/src/funnel/run.rs
@src-tauri/crates/gamelib-launch/tests/single_flight.rs

Host and tree facts (encode, do not rediscover):
- Windows host, Git Bash. The batch runs sequentially on `main` with no worktree, and dt7 to dte have landed before
  this. dtg and dth follow on this checkout, and another session may commit at the same time.
- The tree holds unrelated untracked files (`.planning/debug/*`, `.planning/quick-batches/`, other quick dirs,
  another pending todo). Stage and commit explicit paths only. Never `git add -A`, `git add .` or `git commit -a`.
  Commit with the paths as a pathspec (`git commit -m ... -- <paths>`).
- Never `git checkout -- <file>`: the husky post-checkout hook runs `pnpm i`. To revert a file use
  `git show HEAD:<path> > <path>`.
- `python3` on this host is the Microsoft Store stub. Use `python -I` (or `node -e`).
- `tests/single_flight.rs`, `tests/stub_game.rs`, `tests/funnel.rs` and the crate's unit tests have no cfg gate and
  run here. Nothing in this plan is owed to CI alone.
- Rust shutdown contract: this plan adds no spawn, task, timer or exit work in production code. The notice is a second
  branch of a `tokio::select!` inside the joiner's own future, and that future already ends on the shutdown token
  through `FlightJoin::wait`.
- `gamelib_engine::testing` (`RecordingUi`, `UiEvent`, which derives `PartialEq`) is behind gamelib-engine's
  `testing` feature. The launch crate's tests already import from it (`tests/common/mod.rs` line 18).
  `gamelib-i18n` is a dev-dependency of gamelib-launch.

Measured at `a832fa684`, before dt7: `--test single_flight` 13 passed. dte expects it at 15 after it lands.
`--lib funnel::` 22. Measure PRE again before editing, together with `--test funnel`, `--test stub_game` and
`--test golden_error_handler`, and record all five in SUMMARY.

Prettier facts (`npx prettier --file-info`, measured here):
- `run.rs`, `error_handler.rs`, `tests/common/funnel_rig.rs` and `tests/single_flight.rs` report
  `{ "ignored": false, "inferredParser": null }`. There is no parser for `.rs`, so `--check` would exit 2.
- `golden/single_flight/deltas.json` and the completed todo path report `{ "ignored": true, "inferredParser": null }`.
- So no `npx prettier --check` goes into these verify blocks: it would fail, or be a green that proves nothing.
  `cargo fmt --check` is the `.rs` formatter check, and a `--file-info` loop proves the claim.

Source coverage:

| Source | Item | Covered by |
|--------|------|------------|
| GOAL (todo Problem) | A second Play of a non-Steam game joins silently, only the WR-03 line in `gamelib.log` | Task 1 (the notice at the `Enter::Join` arm; the golden case now shows it after the WR-03 line) |
| GOAL (todo Fix) | Decide whether the non-Steam join notifies | Decided in `<objective>`: yes, the same notice. Recorded in Task 2's Resolution |
| GOAL (todo Fix) | `enter` answers `Join` and the caller notifies: the Rust funnel shows the same notice at its join site | Task 1 (`notify_already_starting` in `run.rs`, the Steam dispatch's key, text and title shape) |
| GOAL (todo Problem) | The flight spans the game's run, so the notice must not hold the join up | Task 1 (the notice races the wait; `a_joiner_whose_title_never_answers_still_ends_with_its_leader`) |
| GOAL (todo `files:`) | `src/backend/launcher.ts`, `launchDispatch.ts` | Task 2 Resolution: `launcher.ts` was deleted in `6a42fbb6e`. `launchDispatch.ts` keeps the Steam notice in TS, unchanged |
| CONTEXT (planner brief) | Golden-delta convention, build on dte's deltas, move the todo to `completed/` | Task 1 (the second delta, applied beside dte's pair-key reshape), Task 2 (`git mv` plus `## Resolution`) |
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A joining non-Steam Play shows the "already starting" notice, recorded as a golden delta</name>
  <files>src-tauri/crates/gamelib-launch/src/funnel/run.rs, src-tauri/crates/gamelib-launch/src/runner/error_handler.rs, src-tauri/crates/gamelib-launch/tests/common/funnel_rig.rs, src-tauri/crates/gamelib-launch/tests/single_flight.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json</files>
  <precondition>dte has landed: `git log --oneline -1 --grep='quick-261128-dte'` prints a commit, `grep -c 'PAIR_KEY_DELTA' src-tauri/crates/gamelib-launch/tests/single_flight.rs` is at least 3, and `golden/single_flight/deltas.json` holds the key `flight-key-is-the-runner-and-app-name-pair`. Halt if not.</precondition>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/funnel/run.rs: the module doc (lines 1-24), the imports, and `run_launch` (the `Enter::Join` and `Enter::Lead` arms).
    - src-tauri/crates/gamelib-launch/src/prepare/epic.rs lines 250-269 (`notify`): the precedent UI-and-catalog call shape.
    - src-tauri/crates/gamelib-launch/src/runner/error_handler.rs lines 1-31 (`title_for`).
    - src-tauri/crates/gamelib-launch/tests/common/funnel_rig.rs lines 1-35 (imports) and 117-124 (`TapeEmitter`, the shape to copy), plus `FunnelRig::ctx` (260-317).
    - src-tauri/crates/gamelib-engine/src/sinks.rs lines 14-29 (`EngineUi`) and src-tauri/crates/gamelib-engine/src/testing.rs lines 325-410 (`UiEvent`, `RecordingUi`).
    - src-tauri/crates/gamelib-launch/tests/single_flight.rs as dte left it: the module doc, `GateHooks` (struct, `new`, `game_title`), `launcher_side`, `to_driver_vocabulary`, `expected_events`, dte's `pair_key_reshape` and consts, `golden_single_flight_compared_at_its_floor`, dte's `the_single_flight_deltas_file_records_the_pair_key`, and `ctx_over`, `settle_tasks` and `a_panicking_leader_releases_and_its_joiner_answers_abandoned` (the shape of a two-Play test over `GateHooks`).
    - The golden case's `expected/<JOIN_CASE>/events.json` (26 events) and `result.json`.
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json as dte left it, for the prose shape of a delta.
  </read_first>
  <behavior>
    - `a_joiner_is_told_the_game_is_already_starting`, over `GateHooks` with a `RecordingUi` and a catalog whose
      `en/gamelib.json` gives `steam.bridge.alreadyLaunching` the text `Already on its way.`. For each of three title
      answers, `Ok("Quail Deluxe")` -> `Quail Deluxe`, `Ok("")` -> `alpha`, and `Err(HookError("gone"))` -> `alpha`:
      - the leader Plays `alpha` (Legendary), and after `settle_tasks` the UI has no event;
      - a second Play of `alpha` joins, and after `settle_tasks` the UI holds exactly
        `[UiEvent::Notify { title: <expected>, body: "Already on its way." }]`;
      - `hooks.finish(0, true)`: both Plays answer `Ok(LaunchStatus::Done)`, the UI still holds that one event, and
        `ctx.flights` is empty.
    - `a_joiner_whose_title_never_answers_still_ends_with_its_leader`: `GateHooks` whose `game_title` never
      answers, and a `RecordingUi`.
      - The leader Plays, then a joiner Plays. `ctx.flights.len()` is 1 and the joiner is not finished.
      - `hooks.finish(0, true)`, then `leader.await` answers `Ok(Done)`.
      - After `settle_tasks`, `joiner.is_finished()` is true (the message names the title that never answered), and
        `joiner.await` answers `Ok(Done)`.
      - The UI has no event, and `ctx.flights` is empty.
      - No timer is involved: an implementation that awaits the title before the wait fails the `is_finished`
        assertion and does not hang.
    - `the_single_flight_deltas_file_records_the_join_notice`:
      - `deltas.json[JOIN_NOTICE_DELTA]` is a string starting with `quick 261128-dtf:`;
      - across `cases()`, `join_notice_reshape(expected_events(&id)).1` is true for exactly one case, `JOIN_CASE`;
      - that case's recorded `events.json` holds no `notify` event, so the delta is still needed;
      - the reshape of its expected events is those events with exactly one event inserted. The inserted event is
        `{"event":"notify","title":"Quail","body":ALREADY_STARTING_TEXT}`. It sits right after the WR-03 log event
        and right before `{"event":"step","op":"finish","launch":0,"value":true}`, both written out as literals in the
        test.
    - dte's `the_single_flight_deltas_file_records_the_pair_key`: its exact-keys assertion now expects the set
      `{PAIR_KEY_DELTA, JOIN_NOTICE_DELTA}`. Its other assertions are unchanged.
    - `golden_single_flight_compared_at_its_floor` keeps comparing 24 cases, with the floor and MANIFEST checks
      unchanged. It applies dte's reshape and this one, and the applied set equals `deltas.json`'s two keys.
    - RED, at HEAD's `run.rs` and `error_handler.rs` with only the rig, test and delta changes added, `--test
      single_flight` fails exactly two tests:
      - `golden_single_flight_compared_at_its_floor` (JOIN_CASE wants a `notify` the replay never wrote);
      - `a_joiner_is_told_the_game_is_already_starting` (no `Notify`).
      - Every other test passes, the two new ones and dte's among them.
    - GREEN: `--test single_flight` is PRE + 3 passed, 0 failed. `--test funnel`, `--test stub_game` (its join test
      runs without a UI and still finds the WR-03 line once), `--test golden_error_handler` and `--lib funnel::` keep
      their PRE counts.
  </behavior>
  <action>
    Measure PRE first. Run `--test single_flight`, `--test funnel`, `--test stub_game`, `--test golden_error_handler`
    and `--lib funnel::`, and record the five passed counts in SUMMARY. Expect `single_flight` at 15 after dte.

    RED first. Write the `funnel_rig.rs` additions, the `single_flight.rs` changes and the delta, and leave `run.rs`
    and `error_handler.rs` as they are. Run `--test single_flight`. Record in SUMMARY which tests fail (the two named
    in `<behavior>`) and that the rest pass. Then write the production change.

    `tests/common/funnel_rig.rs` (no sibling edits it; dtc only reads it):
    - Add `pub struct TapeUi(pub Tape);` next to `TapeEmitter`. Document it as the UI of a replay: every call goes on
      the tape in the TS recorder's vocabulary, so a call the golden does not hold is a mismatch, not a silent pass.
      `impl EngineUi for TapeUi` (import `gamelib_engine::sinks::EngineUi`):
      - `notify` writes `{"kind": "notify", "title", "body"}`;
      - `show_dialog` writes `{"kind": "showDialog", "title", "body", "type": <kind>, "ackId": <ack_id>}` and
        answers `true`;
      - `raise_main_window` writes `{"kind": "raiseMainWindow"}`;
      - `send_to_sidecar` writes `{"kind": "sendToSidecar", "channel", "args"}`.
    - Add `pub fn ctx_with(&self, platform, online, hooks, steps, shell, engine: impl FnOnce(EngineCtx) -> EngineCtx)
      -> LaunchCtx`, holding today's body of `ctx`. It applies `engine` to the built `EngineCtx`, after
      `.with_emitter(..)` and `.with_online(online)` and before the `Arc::new`. `ctx` becomes a one-line delegation
      with the identity closure, so every existing caller builds exactly what it built before. Doc `ctx_with` as the
      context with a caller's own engine additions (a UI, a catalog).

    `tests/fixtures/golden/single_flight/deltas.json`:
    - Add the key `non-steam-join-shows-the-already-starting-notice` after dte's key, keeping the file's one key per
      line, two-space indent and trailing newline. Prose, in the shape of dte's entry:
      - quick 261128-dtf: a second Play of a non-Steam game that joins the launch in flight shows the "already
        starting" notice the Steam dispatch shows. The title is the manager's title, or the app name. The body is
        `gamelib:steam.bridge.alreadyLaunching`. It comes right after the WR-03 joiner line.
      - The TS `launchEventCallback` joined silently, writing only the WR-03 line.
        `launcher_launchSingleFlight--launcheventcallback-single-flight-wr-03-runs-the-body-once-for-two-concurrent-calls-and-shares-the-result`
        records that.
      - The replay's launcher context has a UI that writes to the tape. In that case one `notify` event is inserted
        after the recorded WR-03 line: the title is the app name the case's managers answer, and the body is the en
        text. Every other event, and the other 23 cases, are compared as recorded.
      - `launcher.ts` was deleted in `6a42fbb6e`, so the case is never re-recorded and this delta is its record.
    - Edit no other fixture: not `cases.json`, not `MANIFEST.json`, and no `expected/` file.

    `tests/single_flight.rs`, built on what dtb, dtd and dte left. Their edits stay as they are.
    - Consts near dte's: `JOIN_NOTICE_DELTA` = `"non-steam-join-shows-the-already-starting-notice"`, `JOIN_CASE` =
      the case id above, and `ALREADY_STARTING_TEXT` = `"This game is already starting. Wait for its window to
      open."`. Doc them as the test's own copies of the literals, as dte's are.
    - `GateHooks` gains a field `title: TitleAnswer`, where `TitleAnswer` is a private enum with three variants:
      - `AppName`, today's answer;
      - `Given(Result<String, HookError>)`;
      - `Never`, whose future is `std::future::pending()`.
      `GateHooks::new` sets `AppName`, and `game_title` answers by the variant. Tests set the field after `new`, as
      `panics` is set today.
    - `launcher_side` builds its ctx with `rig.ctx_with(.., |engine| engine.with_ui(Arc::new(TapeUi(rig.tape.clone()))))`.
      Its other arguments are unchanged.
    - `fn join_notice_reshape(events: Vec<Value>) -> (Vec<Value>, bool)`:
      - walk the events in order, remembering the `app` of the latest `step` event whose `op` is `call`;
      - after each `log` event whose `text` is a string ending in `already in progress; joining it (WR-03)`, insert
        `{"event": "notify", "title": <that app>, "body": ALREADY_STARTING_TEXT}`;
      - answer the events and whether anything was inserted.
      Doc it as the joiner's notice that the TS never showed.
    - In `golden_single_flight_compared_at_its_floor`, after dte's pair-key step, pass `want` through
      `join_notice_reshape`. When it inserted, add `JOIN_NOTICE_DELTA` to the applied set. The result is unchanged.
      Keep dte's applied-equals-documented assertion as it is: it now sees two keys.
    - In dte's `the_single_flight_deltas_file_records_the_pair_key`, change only the exact-keys assertion, to the set
      of the two consts.
    - Add the three tests `<behavior>` names. Put the two Play tests next to
      `a_panicking_leader_releases_and_its_joiner_answers_abandoned`, and follow its shape: `runtime().block_on`, a
      `play` closure spawning `run_launch(&ctx, params(RunnerName::Legendary, "alpha"), &FunnelHost::default())`,
      `settle_tasks`, and `hooks.finish`. Build their ctx with `rig.ctx_with(Platform::Linux, true, hooks,
      Arc::new(RecordingSteps::new()), Arc::new(RecordingShell::new()), |engine| ..)`. The closure adds the
      `RecordingUi` (as `Arc<dyn EngineUi>`) and, in the first test, `.with_i18n(Arc::new(Catalog::load(..)))`. The
      catalog loads from a `locales/en/gamelib.json` written under `rig.home.root()`. Use a fresh rig per title answer.
    - Module doc:
      - first paragraph: "so the joiner line, its notice and the absence of a second log are compared". Add "and a
        joiner whose title never answers" to the list of Rust-only tests;
      - the `onjoin-notifier-is-the-callers` bullet: the funnel writes the WR-03 line and, since quick 261128-dtf,
        shows the already-starting notice, and the Steam dispatch of 88.3-11 shows its own;
      - change dte's "holds one delta" clause to two;
      - add a bullet after dte's: `non-steam-join-shows-the-already-starting-notice`
        (`golden/single_flight/deltas.json`, quick 261128-dtf). The launcher replay's context writes its UI calls to
        the tape, and the joiner's notice follows its WR-03 line.
    - Do not change `SINGLE_FLIGHT_FLOOR`, `replay`, `to_driver_vocabulary`, `expected_events`, dte's reshape or any
      other test.

    `src/runner/error_handler.rs`:
    - Make `title_for` `pub(crate)`, with its body unchanged. Its doc becomes: the title a notice or dialog names a
      game by (`resolveTitleForGame`), shared by the force-uninstall dialog and the funnel's join notice. That is the
      app name when there are no hooks, when the hook fails, or when it answers an empty string.

    `src/funnel/run.rs`:
    - Two consts beside `Failure`:
      - `ALREADY_STARTING_KEY` = `"gamelib:steam.bridge.alreadyLaunching"`;
      - `ALREADY_STARTING_DEFAULT` = the en text, verbatim.
      Doc them as the Steam dispatch's notice (`launchDispatch.ts` `notifyAlreadyLaunching`), whose key is shared so
      that both launch paths say the same thing (quick 261128-dtf).
    - `async fn notify_already_starting(ctx: &LaunchCtx, runner: RunnerName, app_name: &str)`:
      - it answers at once when `ctx.engine.ui` is `None`, so a headless join asks no title;
      - otherwise it takes the title from `crate::runner::error_handler::title_for`;
      - it renders the body with `ctx.engine.i18n.t(ALREADY_STARTING_KEY, ALREADY_STARTING_DEFAULT, &Map::new())`
        (`t`, not `t_unescaped`: the text has no params);
      - it calls `ui.notify(&title, &body)` once.
    - In the `Enter::Join` arm, keep the WR-03 line as it is, with the same text and level. Then:
      - bind `join.wait(&ctx.engine.shutdown)` to a local and `tokio::pin!` it;
      - `tokio::select!` it, `biased;`, first branch `&mut wait`, second branch `notify_already_starting(ctx, runner,
        &params.app_name)` followed by awaiting `wait`;
      - feed the answer to the existing `Ok`/`Err` match.
      Comment it: the notice races the wait, so a slow title never holds the joiner past its leader, and a leader
      that settles first needs no notice (quick 261128-dtf). The `Enter::Lead` arm is untouched.
    - Module doc, first paragraph: a second Play joins the first, gets its result and is told so with the notice
      the Steam dispatch shows (WR-03, quick 261128-dtf).
    - Add `Map` to the `serde_json` import. Add nothing else.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch` before the checks.

    If JOIN_CASE replays differently from the reshaped expectation, or if any other launcher case gains a tape event,
    stop and report the difference in SUMMARY. Do not edit a recorded fixture to make it pass.

    Commit once, staging only the five paths:
    - `git add` the five paths.
    - `git commit -m "feat(quick-261128-dtf): a second Play of a non-Steam game shows the already-starting notice the Steam dispatch shows, recorded in golden/single_flight/deltas.json" -m "<body>" -- <the five paths>`.
    - The body has three bullets:
      - funnel: the join arm writes the WR-03 line, then races its wait against the notice. The notice uses the
        `gamelib:steam.bridge.alreadyLaunching` key and the manager's title through `title_for`;
      - golden: `non-steam-join-shows-the-already-starting-notice`, and the launcher replay's UI writes to the tape.
        Recorded fixtures are untouched;
      - tests: the notice with three title answers, a title that never answers, and the deltas-file test.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight   # passed count, 0 failed [PRE=15 after dte, measured first EXPECT==PRE+3 GUARD MUTATION: delete the ui.notify call (the floor test and a_joiner_is_told_the_game_is_already_starting fail); await notify_already_starting before the wait instead of racing it (a_joiner_whose_title_never_answers_still_ends_with_its_leader fails); drop the `gamelib:` prefix from the key (a_joiner_is_told_the_game_is_already_starting fails on the body)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test funnel   # passed count, 0 failed: ctx delegates to ctx_with, so funnel replays are unchanged [PRE measured first EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test stub_game   # passed count, 0 failed: the no-UI join still writes the WR-03 line once [PRE=15 per dtd, measured first EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_error_handler   # passed count, 0 failed: title_for's body is unchanged [PRE measured first EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib funnel::   # passed count, 0 failed [PRE measured first, 22 @a832fa684 EXPECT==PRE]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>f=src-tauri/crates/gamelib-launch/src/funnel/run.rs; printf '%s %s %s %s\n' "$(grep -v '^[[:space:]]*//' $f | grep -c '"gamelib:steam.bridge.alreadyLaunching"')" "$(grep -v '^[[:space:]]*//' $f | grep -c 'notify_already_starting(')" "$(grep -c 'already in progress; joining it (WR-03)' $f)" "$(grep -c 'pub(crate) async fn title_for' src-tauri/crates/gamelib-launch/src/runner/error_handler.rs)"   # the key once in code, the fn defined and called, the WR-03 text unchanged, title_for shared [HEAD="0 0 1 0" EXPECT=="1 2 1 1" @a832fa684 GUARD MUTATION: reword the WR-03 line]</automated>
    <automated>node -e "const fs=require('fs');const en=JSON.parse(fs.readFileSync('public/locales/en/gamelib.json','utf8')).steam.bridge.alreadyLaunching;const rs=fs.readFileSync('src-tauri/crates/gamelib-launch/src/funnel/run.rs','utf8');const ts=fs.readFileSync('src/backend/storeManagers/steam/launchDispatch.ts','utf8');console.log(rs.includes(JSON.stringify(en)), ts.includes('gamelib:steam.bridge.alreadyLaunching'))"   # the Rust default is the shipped en text verbatim, and the key is the one the Steam dispatch uses [HEAD="false true" EXPECT=="true true" @a832fa684 GUARD MUTATION: change one word of ALREADY_STARTING_DEFAULT]</automated>
    <automated>f=src-tauri/crates/gamelib-launch/tests/single_flight.rs; printf '%s %s %s\n' "$(grep -c 'JOIN_NOTICE_DELTA' $f)" "$(grep -c 'TapeUi' $f)" "$(grep -c 'impl EngineUi for TapeUi' src-tauri/crates/gamelib-launch/tests/common/funnel_rig.rs)"   # the delta is named and applied, the launcher replay uses the tape UI [HEAD="0 0 0" EXPECT: first>=3, second>=1, third==1 @a832fa684]</automated>
    <automated>node -e "const d=JSON.parse(require('fs').readFileSync('src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json','utf8'));const k='non-steam-join-shows-the-already-starting-notice';console.log(Object.keys(d).length, String(d[k]).startsWith('quick 261128-dtf:'), typeof d['flight-key-is-the-runner-and-app-name-pair'])"   # valid JSON, two keys, the reason's prefix, dte's key kept [after dte="1 false string" EXPECT=="2 true string"]</automated>
    <automated>sha=$(git log -1 --format=%H --grep='quick-261128-dtf' -- src-tauri/crates/gamelib-launch/src/funnel/run.rs) && test -n "$sha" && fx=$(git show --name-only --format= "$sha" -- src-tauri/crates/gamelib-launch/tests/fixtures) && all=$(git show --name-only --format= "$sha") && untracked=$(git ls-files --others --exclude-standard src-tauri/crates/gamelib-launch/tests/fixtures) && test "$fx" = "src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json" && test "$(printf '%s\n' "$all" | wc -l)" -eq 5 && test -z "$untracked"   # exit status: the commit holds exactly the five paths, deltas.json the only fixture, nothing added [HEAD=1 EXPECT==0 @a832fa684 GUARD MUTATION: insert the notify event into JOIN_CASE's events.json]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/funnel/run.rs src-tauri/crates/gamelib-launch/src/runner/error_handler.rs src-tauri/crates/gamelib-launch/tests/common/funnel_rig.rs src-tauri/crates/gamelib-launch/tests/single_flight.rs src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (four .rs files with no parser, deltas.json ignored), so no npx prettier --check is written; cargo fmt above is the formatter check [HEAD=0 EXPECT==0 GUARD MUTATION: add src/backend/storeManagers/steam/launchDispatch.ts to the list]</automated>
  </verify>
  <done>
    - A second Play of a non-Steam game that joins shows one notice. The title is the manager's title or the app
      name. The body is the Steam dispatch's key and text. It comes after the unchanged WR-03 line.
    - The leader and a non-joining Play show none. A headless join is silent. A title that never answers does not
      hold the joiner past its leader.
    - The 24 golden single_flight cases replay. `non-steam-join-shows-the-already-starting-notice` is documented and
      applied to its one case, beside dte's delta. No recorded fixture is edited.
    - `--test single_flight` is PRE+3 passed. `--test funnel`, `--test stub_game`, `--test golden_error_handler`,
      `--lib funnel::`, clippy and rustfmt are unchanged.
    - PRE and RED (the two named tests failing, the rest passing) are recorded in SUMMARY. One commit holds exactly
      the five paths.
  </done>
</task>

<task type="auto">
  <name>Task 2: Close the todo with its Resolution, refresh the graph</name>
  <files>.planning/todos/completed/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md (28 lines)
    - .planning/todos/completed/2026-11-25-gog-dummy-install-copies-to-an-empty-path-when-winepath-answers-nothing.md, its `## Resolution` section only (line 27 on: a `## Resolution (quick <id>, <date>)` heading, then bold-lead paragraphs in plain prose)
  </read_first>
  <action>
    - Run `git mv .planning/todos/pending/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md .planning/todos/completed/`.
      Use `git mv`, not a copy and a delete.
    - Leave the frontmatter alone. `completed/` is exempt from the todo gate, and the three triage keys are already
      present.
    - Append `## Resolution (quick 261128-dtf, 2026-11-28)`, in the plain prose of the sibling completed todos.
      Cover:
      - **Decision.** The non-Steam join notifies, with the same notice as the Steam dispatch: the same key
        `gamelib:steam.bridge.alreadyLaunching`, the same default text, the manager's title, and an OS notification.
        The key is shared so the two launch paths cannot drift. The text is the Steam one verbatim. Like the Steam
        dispatch's, it is shown for any join while the flight is held, and for the funnel that is the game's whole
        run.
      - **Change.**
        - `run_launch`'s join arm keeps the WR-03 line, then races the join's wait against `notify_already_starting`.
          A slow or dead title hook never holds the joiner past its leader, a leader that settles first needs no
          notice, and a context with no UI (the CLI) joins silently and asks no title.
        - `title_for` in `runner/error_handler.rs` is now shared (`pub(crate)`).
        - No spawn, task or timer was added.
      - **Golden.**
        - `golden/single_flight/deltas.json` records `non-steam-join-shows-the-already-starting-notice` beside dte's
          pair-key delta.
        - The launcher replay's context has a tape UI (`TapeUi`, `FunnelRig::ctx_with`), so the notice is compared
          at its place right after the WR-03 line, and the four other launcher cases prove no stray notice.
        - No recorded file is edited.
        - `a_joiner_is_told_the_game_is_already_starting`, `a_joiner_whose_title_never_answers_still_ends_with_its_leader`
          and `the_single_flight_deltas_file_records_the_join_notice` pin it.
      - **`files:`.**
        - `src/backend/launcher.ts` was deleted in `6a42fbb6e`.
        - `src/backend/storeManagers/steam/launchDispatch.ts` is unchanged: the Steam dispatch keeps its own TS
          notice through `notifyAlreadyLaunching`.
      - **Verified.** The counts from Task 1 (`--test single_flight` PRE+3, `--test funnel`, `--test stub_game`,
        `--test golden_error_handler` and `--lib funnel::` unchanged, clippy and rustfmt clean) and Task 1's commit
        sha.
    - Name no user path.
    - Run `graphify update .` (CLAUDE.md: after modifying code). `graphify-out/` is gitignored, so nothing from it is
      staged.
    - Commit only the rename:
      `git commit -m "docs(quick-261128-dtf): close the silent non-Steam launch join todo" -m "<one line>" -- .planning/todos/pending/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md .planning/todos/completed/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md`.
      End the message with the Co-Authored-By trailer from the session's attribution reminder.
    - Leave PLAN, SUMMARY and STATE to the quick workflow's own docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md && test ! -e .planning/todos/pending/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md   # exit status [HEAD=1 EXPECT==0 @a832fa684]</automated>
    <automated>grep -c '^## Resolution (quick 261128-dtf, 2026-11-28)$' .planning/todos/completed/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md   # the file is absent at HEAD [HEAD=error:2 EXPECT==1 @a832fa684]</automated>
    <automated>grep -c 'gamelib:steam.bridge.alreadyLaunching\|non-steam-join-shows-the-already-starting-notice\|6a42fbb6e\|notifyAlreadyLaunching' .planning/todos/completed/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md   # the Resolution names the key, the delta, the TS deletion and the kept Steam notice [HEAD=error:2 EXPECT>=4 @a832fa684]</automated>
    <automated>s=$(git log -1 --format=%s -- .planning/todos/completed/2026-11-28-non-steam-launch-join-is-silent-while-steam-tells-the-user.md) && printf '%s\n' "$s" | grep -c '^docs(quick-261128-dtf)'   # the rename is committed; git's status is captured before the grep [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>pnpm -s planning-gates   # gates passed of 12; the todo gate covers pending/ only [HEAD=12 EXPECT==12 @a832fa684]</automated>
    Formatter: the only path written is under `.planning/` and is prettier-ignored (`{ "ignored": true, "inferredParser": null }`, measured on the completed path), so no `npx prettier --check` is written. It would be a green that proves nothing.
  </verify>
  <done>
    - The todo is in `.planning/todos/completed/`, moved by `git mv` with its history kept.
    - Its Resolution records the decision, the raced notice, the golden delta, the three tests and the `files:` note.
    - The rename is committed alone. Planning gates pass 12 of 12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer / tray / deep link -> `run_launch` | A second Play of an app name already in flight |
| `run_launch` -> sidecar `game_title` hook | The title comes from the TS manager over the sidecar RPC, which may be slow, fail or never answer |
| `run_launch` -> OS notification (`ShellEngineUi::notify`) | The game title and a fixed catalog text, shown to the user |
| recorded golden -> replay | The 24 recorded `golden/single_flight` cases are the only record of the deleted TS funnel, and a second delta reshapes one |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-dtf-01 | Denial of Service | a title hook that hangs holds the joiner forever, past its leader (Pitfall 8) | medium | mitigate | The notice is the second branch of a `biased` `tokio::select!` against `&mut wait`, so the leader's result or the shutdown token ends the joiner whatever the title does. `a_joiner_whose_title_never_answers_still_ends_with_its_leader` asserts it with no timer |
| T-dtf-02 | Information Disclosure | the notice or the log carries more than the game's title | low | mitigate | The body is a fixed catalog text with no params (`t` with an empty map). The title is the manager's title, which the Steam dispatch already shows. The WR-03 log line is unchanged, and no title reaches a log through this path |
| T-dtf-03 | Spoofing | a notice for the wrong game | low | mitigate | The notice is raised only in the `Enter::Join` arm, for the app the joiner pressed. dte's pair key keeps a join to the same (runner, app) pair. The golden's four non-joining launcher cases assert no notice |
| T-dtf-04 | Tampering | the recorded goldens | medium | mitigate | Only `deltas.json` changes, with a reason. The commit gate proves no `expected/`, `cases.json` or `MANIFEST.json` byte moved. The floor test proves both deltas are applied and documented, and the deltas-file test pins the one case |
| T-dtf-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded, and `Cargo.lock` is untouched, so there is no legitimacy gate to run |
</threat_model>

<verification>
- Task 1's battery is green on this host:
  - `--test single_flight` PRE+3 passed, the 24-case replay among them;
  - `--test funnel`, `--test stub_game`, `--test golden_error_handler` and `--lib funnel::` at their PRE counts;
  - clippy `-D warnings` and `cargo fmt --check` exit 0;
  - the key appears once in code, its default is the shipped en text, and the WR-03 text is unchanged;
  - `deltas.json` is valid with two keys, the only fixture changed, in a five-path commit.
- PRE and RED were observed before the implementation and are recorded in SUMMARY.
- Task 2's battery: the todo has moved and holds its Resolution, the rename is committed, and the planning gates pass
  12 of 12.
- Nothing is owed to CI alone: every test named here has no cfg gate.
</verification>

<success_criteria>
- Pressing Play on a non-Steam game whose launch is already in flight shows the "already starting" notice. It has
  the same key, text and title shape as the Steam dispatch's, and never delays the join.
- The 24 golden single_flight cases replay. The one changed outcome is a documented delta, and no recorded fixture
  is edited.
- The todo is in `.planning/todos/completed/` with a Resolution section.
</success_criteria>

<output>
Create `.planning/quick/261128-dtf-fix-the-todo-at-planning-todos-pending-2026-11-28-non-steam/261128-dtf-SUMMARY.md` when done.
</output>
