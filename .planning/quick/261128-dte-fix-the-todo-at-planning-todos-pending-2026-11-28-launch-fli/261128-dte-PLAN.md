---
phase: quick-261128-dte
plan: 01
type: execute
wave: 8
depends_on:
  - "261128-dtb"
  - "261128-dtd"
files_modified:
  - src-tauri/crates/gamelib-launch/src/funnel/flights.rs
  - src-tauri/crates/gamelib-launch/tests/single_flight.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json
  - .planning/todos/pending/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md
  - .planning/todos/completed/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md
files_deleted:
  - .planning/todos/pending/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md
autonomous: true
requirements:
  - "quick:261128-dte"

must_haves:
  truths:
    - "The launch single-flight table keys a flight by the pair (runner, app name). Runner `a` with app `b:c` and runner `a:b` with app `c` are two flights: each leads and neither joins the other, through `LaunchFlights::enter`, `begin_owned` and `wait`, and through the `launch_flight_begin` / `launch_flight_wait` / `launch_flight_end` ops the sidecar calls"
    - "The same pair still joins exactly as before. Every other single-flight behaviour holds: one lock decides, a guard releases only its own serial, a dropped guard answers `abandoned`, a joiner ends on shutdown, and sidecar flights release at EOF"
    - "`single-flight--the-key-is-runner-and-app-name-joined-by-a-colon` still replays inside `golden_single_flight_compared_at_its_floor` (24 cases, floor 24). Its changed outcome is the documented delta `flight-key-is-the-runner-and-app-name-pair` in `golden/single_flight/deltas.json`: the second caller leads instead of joining and stays pending. The floor test applies the delta to exactly that one case and requires the applied set to equal the documented set. The other 23 cases replay as recorded. No recorded `expected/`, `cases.json` or `MANIFEST.json` byte changes"
    - "Nothing outside the table changes: the funnel's `run_launch` call, the op handlers in `lib.rs` and the TS shim `src/backend/launchrust/flights.ts` are untouched, since the shim already sends `{ runner, appName }` as two fields"
    - "The todo has moved from `.planning/todos/pending/` to `.planning/todos/completed/` by `git mv` and gained a `## Resolution (quick 261128-dte, 2026-11-28)` section"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/funnel/flights.rs
      provides: "The table keyed by a private `FlightKey` pair: `Inner.entries`, `Inner::release`, `FlightGuard.key`, `enter` and `wait` build and look up the pair. No public joined-string key. The module doc says the table keys by the pair (quick 261128-dte). One unit test, `a_colon_in_a_name_never_makes_two_pairs_one_flight`, replaces the joined-string test"
      contains: "HashMap<FlightKey, Entry>"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json
      provides: "The one delta `flight-key-is-the-runner-and-app-name-pair`: why the replay compares the colon case's second caller as a leader"
      contains: "flight-key-is-the-runner-and-app-name-pair"
    - path: src-tauri/crates/gamelib-launch/tests/single_flight.rs
      provides: "`recorded_key` (the golden's `key` label), `pair_key_callers` and `pair_key_reshape` (the delta), the floor test applying it and checking applied == documented, `the_single_flight_deltas_file_records_the_pair_key`, and `two_pairs_with_one_joined_text_lead_two_flights_through_the_flight_ops`. The module doc names the delta"
      contains: "two_pairs_with_one_joined_text_lead_two_flights_through_the_flight_ops"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/lib.rs
      to: src-tauri/crates/gamelib-launch/src/funnel/flights.rs
      via: "launch_flight_begin -> flight_key_arg -> ctx.flights.begin_owned(&call.runner, &call.app_name) -> enter -> key_of(runner, app_name) as a (String, String) pair -> entries.get(&key)"
      pattern: "HashMap<FlightKey, Entry>"
    - from: src-tauri/crates/gamelib-launch/tests/single_flight.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json
      via: "golden_single_flight_compared_at_its_floor applies pair_key_reshape to each case whose pair_key_callers is non-empty, notes the delta, and asserts the applied set equals deltas.json's keys"
      pattern: "flight-key-is-the-runner-and-app-name-pair"
---

<objective>
Key the launch single-flight table by the pair (runner, app name) instead of the text `<runner>:<appName>`, so two
different pairs that join to the same text can no longer share one flight. Record the one golden case that captured
the collision on purpose as a documented delta, following the todo's Fix. Then close the todo.

What the code does today (measured at `a832fa684`, `src-tauri/crates/gamelib-launch/src/funnel/flights.rs`; no
sibling of this batch touches this file, so the line numbers hold):
- `Inner.entries` is `Mutex<HashMap<String, Entry>>` (line 59). `Inner::release(&self, key: &str, serial)` is at
  line 65, and `FlightGuard.key` is a `String` (line 251).
- `LaunchFlights::key_of` (lines 143-146, public) formats runner, a colon and the app name. `enter` (149) and `wait`
  (193) both key through it. `begin_owned` goes through `enter`.
- The module doc (lines 4-5) records the collision as a D-20 candidate: `('a', 'b:c')` and `('a:b', 'c')` share one
  flight. The "Not only the funnel" paragraph (16-21) says the Steam dispatch "can lead `steam:<appId>`".
- Unit tests: `a_late_release_never_removes_a_newer_entry` (349) removes the string key `"nile:gamma"` from
  `inner.entries` directly. `the_key_is_the_runner_and_the_app_name_joined_by_a_colon` (395) pins the joined text.
- The sidecar reaches the table through `launch_flight_begin` / `launch_flight_wait` (`lib.rs` 141-185).
  `flight_key_arg` (592) accepts any runner and app name that pass `run_id`: bounded, with no `/`, `\` or control
  character. A colon passes, so the collision is reachable over the op from any runner string, not only from the
  closed `RunnerName` set the funnel uses.

The golden (`tests/fixtures/golden/single_flight`, recorded by 88.3-02 from the TS, read and never edited):
- `single-flight--the-key-is-runner-and-app-name-joined-by-a-colon` has `kind: flights` and three steps: `begin`
  first (`a`, `b:c`, onJoin notify), `begin` second (`a:b`, `c`, onJoin notify), `settle` first 1.
- Its `events.json` holds 8 events. In order: step; `run` first key `a:b:c`; step; `joined` second key `a:b:c`
  `samePromiseAsOwner: true`; `onJoin` second key `a:b:c`; step settle; `received` first value 1; `received` second
  value 1. Its `result.json` is `{received: {first: {value: 1}, second: {value: 1}}, pending: []}`.
- Measured with a node scan over all 24 cases (19 `flights`, 5 `launcher`): this is the only case where a
  `begin`/`probe` on the same `table` gives the same joined text as an earlier one from a different pair. Its only
  such caller is `second`.
- `golden/single_flight/deltas.json` is `{}` today, and the replay's module doc says so. No code reads the file.

The new outcome of that case:
- first leads (`run`, key label `a:b:c`) and second leads too: its `joined` becomes `run` with the same key label,
  and its `onJoin` and `received` events are gone.
- first receives 1 at the settle. second stays pending, because the case never settles it.
- The result is `{received: {first: {value: 1}}, pending: ["second"]}`.
- The `key` in every event stays the recorded `<runner>:<appName>` text. It is a label in the golden's vocabulary
  that the 23 other cases also carry, not the table key.
- Following quick 261128-a20 (`10cba6fe5`) and dt8, this goes in `deltas.json` with a replay reshape, and no recorded
  file is edited.

Built on siblings (they run first, on this checkout):
- dtb adds a drop pass inside `expected_events` and a module-doc bullet `save-upload-sends-no-first-done` to
  `tests/single_flight.rs`, and keeps `golden/single_flight/deltas.json` as `{}`.
- dtd edits the scenario double's `launch_facts` and `facts_json` in the same file.
- This plan leaves all three as they land. The reshape goes after `expected_events` and does not go inside it.

Purpose: a launch of one game can never join, or answer with, a launch of another game whose runner and name happen
to join to the same text. That is a latent trap today and reachable over the sidecar op.
Output: the pair-keyed table, the golden delta and its replay reshape, three tests (one commit), then the todo closed
(a second commit).
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md
@.planning/quick/261128-dtb-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-sen/261128-dtb-PLAN.md
@.planning/quick/261128-dtd-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-fun/261128-dtd-PLAN.md
@src-tauri/crates/gamelib-launch/src/funnel/flights.rs
@src-tauri/crates/gamelib-launch/tests/single_flight.rs

Host and tree facts (encode, do not rediscover):
- Windows host, Git Bash, running sequentially on `main` with no worktree. dt7 to dtd have landed before this runs.
  dtf to dth follow on this checkout, and another session may commit at the same time.
- The tree holds unrelated untracked files (`.planning/debug/*`, `.planning/quick-batches/`, other quick dirs,
  another pending todo). Stage and commit explicit paths only. Never `git add -A`, `git add .` or `git commit -a`.
  Commit with the paths as a pathspec (`git commit -m ... -- <paths>`).
- Never `git checkout -- <file>`: the husky post-checkout hook runs `pnpm i`. To revert a file use
  `git show HEAD:<path> > <path>`.
- `python3` on this host is the Microsoft Store stub. Use `python -I` (or `node -e`).
- `tests/single_flight.rs` and the `flights.rs` unit tests have no cfg gate and run here. Nothing in this plan is
  owed to CI alone.
- Rust shutdown contract: this plan adds no spawn, task, timer or exit work in production code. The new tests drive
  the existing ops on the test runtime, as `the_flight_ops_drive_the_same_table_with_fixed_replies` does.

Measured at `a832fa684`, before dt7: `--lib flights::` 6 passed (152 filtered out), `--test single_flight` 13 passed,
`--lib funnel::` 22. dtb and dtd each expect `single_flight` to stay at 13. Measure PRE again before editing and
record it in SUMMARY.

Prettier facts (`npx prettier --file-info`, measured):
- `flights.rs` and `tests/single_flight.rs` report `{"ignored":false,"inferredParser":null}`: no parser for `.rs`,
  so `--check` would exit 2.
- `golden/single_flight/deltas.json` and both todo paths report `{"ignored":true,"inferredParser":null}`.
- So no `npx prettier --check` goes into these verify blocks: it would fail, or be a green that proves nothing.
  `cargo fmt --check` is the `.rs` formatter check, and a `--file-info` loop proves the claim.

Source coverage:

| Source | Item | Covered by |
|--------|------|------------|
| GOAL (todo Problem) | `('a', 'b:c')` and `('a:b', 'c')` both key as `a:b:c`, so the second joins the first | Task 1 (pair key; unit test and op-level test both lead) |
| GOAL (todo Fix) | Key the table by the pair `(runner, app_name)`, not a joined string | Task 1 (`FlightKey` pair in `entries`, `release`, `FlightGuard`, `enter`, `wait`; no public joined key) |
| GOAL (todo Fix) | Change the golden case `single-flight--the-key-is-runner-and-app-name-joined-by-a-colon` with it | Task 1 (delta `flight-key-is-the-runner-and-app-name-pair` plus the replay reshape; recorded files untouched, per the batch's golden-delta convention) |
| GOAL (todo `files:`) | `src/backend/launchSingleFlight.ts` | Task 2 Resolution: deleted in 88.3-18 (`115270e4e`); the shim `launchrust/flights.ts` already sends the pair as two fields |
| CONTEXT (planner brief) | Golden-delta convention, sibling reuse, move the todo to `completed/` | Task 1 (delta, built after dtb's and dtd's edits), Task 2 (`git mv` plus `## Resolution`) |
| RESEARCH (measured here) | The collision is reachable over `launch_flight_begin`, since `run_id` admits a colon | Task 1 (`two_pairs_with_one_joined_text_lead_two_flights_through_the_flight_ops`) |
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The single-flight table keys a flight by the (runner, app name) pair, recorded as a golden delta</name>
  <files>src-tauri/crates/gamelib-launch/src/funnel/flights.rs, src-tauri/crates/gamelib-launch/tests/single_flight.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json</files>
  <precondition>dtb and dtd have landed: `grep -c 'save-upload-sends-no-first-done' src-tauri/crates/gamelib-launch/tests/single_flight.rs` is at least 1, and `git log --oneline -1 --grep='quick-261128-dtd'` prints a commit; halt if not.</precondition>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/funnel/flights.rs, the whole file (399 lines at `a832fa684`). Read the module doc, `Inner` and `Inner::release`, `key_of`, `enter`, `begin_owned`, `wait`, `FlightGuard`, and the unit tests with the `lead`/`join` helpers.
    - src-tauri/crates/gamelib-launch/tests/single_flight.rs:
      - the module doc (lines 1-31, plus dtb's bullet);
      - `Driver::begin` and `Driver::probe` (365-436 at `a832fa684`), which take the table's key function for the `key` field of their events;
      - `expected_events` (525-557 plus dtb's drop pass);
      - `golden_single_flight_compared_at_its_floor` (600-627);
      - `the_flight_ops_drive_the_same_table_with_fixed_replies` (1105-1205), the op-driving shape to copy.
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/cases.json, the colon case (search its id), and its `expected/<id>/events.json` and `result.json`.
    - `git show 10cba6fe5 -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json`: the precedent delta's prose shape (quick id, what Rust does, what the TS did, which cases, what the replay compares, why it is never re-recorded).
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs, `GALAXY_DUMMY_SKIP_DELTA` (line 94) and `the_prepare_wine_deltas_file_records_the_galaxy_dummy_skip` (2134): the precedent's own-copy-of-the-literal const and its deltas-file test.
  </read_first>
  <behavior>
    - `flights.rs` unit test `a_colon_in_a_name_never_makes_two_pairs_one_flight` replaces
      `the_key_is_the_runner_and_the_app_name_joined_by_a_colon`:
      - `lead(&flights, "a", "b:c")` and `lead(&flights, "a:b", "c")` both lead, and `flights.len()` is 2;
      - `join(&flights, "a", "b:c")` joins the first;
      - settling the first gives that joiner the first's value, and `flights.len()` is 1 afterwards (the second is
        still held);
      - dropping the second leaves the table empty.
    - `a_late_release_never_removes_a_newer_entry` keeps its assertions and removes its entry by the pair.
    - `single_flight.rs` test `two_pairs_with_one_joined_text_lead_two_flights_through_the_flight_ops`, through
      `gamelib_launch::dispatch` as the existing ops test does:
      - `launch_flight_begin` `{runner: "a", appName: "b:c"}` answers `{lead: <id1>}`;
      - `launch_flight_begin` `{runner: "a:b", appName: "c"}` answers `{lead: <id2>}`, not `{join: true}`;
      - `ctx.flights.len()` is 2;
      - a third begin of `{runner: "a", appName: "b:c"}` answers `{join: true}`;
      - `launch_flight_end` `{flightId: id1, result: 1}` answers `true` and leaves `ctx.flights.len()` at 1;
      - `launch_flight_wait` `{runner: "a:b", appName: "c"}`, spawned and settled, then `launch_flight_end` id2 with
        `2`: the waiter receives `2`, not `1`;
      - the table is empty at the end.
    - `single_flight.rs` test `the_single_flight_deltas_file_records_the_pair_key`:
      - `deltas.json`'s keys are exactly `[PAIR_KEY_DELTA]`, and the reason starts with `quick 261128-dte:`;
      - across `cases()`, `pair_key_callers` is non-empty for exactly one case, `COLON_CASE`, with `["second"]`;
      - that case's recorded `events.json` still holds a `joined` event for `second`, so the delta is still needed;
      - `pair_key_reshape` of that case's recorded events and result gives exactly the 6 events and the result that
        `<objective>` lists, written out as literals in the test.
    - `golden_single_flight_compared_at_its_floor` keeps comparing 24 cases, and its floor and MANIFEST checks are
      unchanged. It now compares each case against the reshaped expectation, applies the delta to one case, and
      asserts the applied set equals `deltas.json`'s key set.
    - RED, at the code of HEAD with only the tests, the reshape, the label helper and the delta added:
      - `--lib flights::` fails `a_colon_in_a_name_never_makes_two_pairs_one_flight` (the second `lead` panics
        `expected to lead a:b:c`) and passes the other 5;
      - `--test single_flight` fails `golden_single_flight_compared_at_its_floor` (got `joined`, want `run` for
        `second`) and the op-level test (the second begin answers `{join: true}`). The other 13, the deltas-file
        test among them, pass.
    - GREEN: `--lib flights::` is PRE (6) passed, `--test single_flight` PRE + 2 (15) passed, 0 failed in each.
      `--test funnel` and `--lib funnel::` keep their PRE counts.
  </behavior>
  <action>
    Measure PRE first. Run `--lib flights::`, `--lib funnel::`, `--test single_flight` and `--test funnel`, and
    record the four passed counts in SUMMARY. Expect 6, 22 (or what dt7 to dtd left), 13, and whatever dtd left.

    RED first. Write `deltas.json`, the `single_flight.rs` changes and the new `flights.rs` unit test (dropping the
    joined-text test), and keep the table's code as it is. Run `--lib flights::` and `--test single_flight`. Record
    in SUMMARY which tests fail (the three named in `<behavior>`) and that the rest pass. Then change the table.

    `tests/fixtures/golden/single_flight/deltas.json`:
    - Replace `{}` with one key, `flight-key-is-the-runner-and-app-name-pair`. Write it one key per line, two-space
      indent and a trailing newline, the shape `golden/prepare_wine/deltas.json` has. Prose in the precedent's shape:
      - quick 261128-dte: the Rust single-flight table keys a flight by the pair (runner, app name), so runner `a`
        with app `b:c` and runner `a:b` with app `c` are two flights.
      - The TS table (`launchSingleFlight.ts`) keyed the joined text `<runner>:<appName>`, so the second joined the
        first on `a:b:c`. `single-flight--the-key-is-runner-and-app-name-joined-by-a-colon` records that collision
        on purpose.
      - In that one case the replay compares the second caller as a leader. Its `joined` event becomes a `run` event
        with the same `key` label, its `onJoin` and `received` events are dropped, and it moves from `received` to
        `pending` (the case never settles it).
      - The `key` of every event stays the recorded `<runner>:<appName>` text, a label only. Every other event of
        the case and the other 23 cases are compared as recorded.
      - `launchSingleFlight.ts` was deleted in 88.3-18, so the case is never re-recorded and this delta is its record.
    - Edit no other fixture. That means not `cases.json` (the case's note stays as recorded), not `MANIFEST.json`,
      and no `expected/` file.

    `tests/single_flight.rs`, built on what dtb and dtd left. Their drop pass, their bullet and their double edits
    stay as they are.
    - Two consts near `SINGLE_FLIGHT_FLOOR`:
      - `PAIR_KEY_DELTA` = `"flight-key-is-the-runner-and-app-name-pair"`;
      - `COLON_CASE` = `"single-flight--the-key-is-runner-and-app-name-joined-by-a-colon"`.
      - Doc them as the test's own copies of the literals, as `GALAXY_DUMMY_SKIP_DELTA` is.
    - `fn recorded_key(runner: &str, app: &str) -> String` formats runner, a colon and the app. Doc it as the TS key
      text that the golden's events carry as their `key` label. The table keys by the pair (quick 261128-dte), so
      this is a label only.
    - In `Driver::begin` and `Driver::probe`, build the event `key` with `recorded_key(runner, app)`. It replaces
      the table's key function, which this plan makes private. Change nothing else in either.
    - `fn pair_key_callers(case: &Value) -> Vec<String>`:
      - walk the case's `begin` and `probe` steps in order;
      - remember the first `(runner, app)` seen for each `(table or "main", recorded_key)`;
      - collect, in step order, each caller whose step gives an already-seen `(table, recorded_key)` from a different
        `(runner, app)`;
      - doc it as the callers the TS joined only through the joined text.
    - `fn pair_key_reshape(callers: &[String], events: Vec<Value>, result: Value) -> (Vec<Value>, Value)`:
      - a `joined` event of a listed caller becomes `{"event": "run", "caller": <c>, "key": <its key>}`;
      - drop that caller's `onJoin` and `received` events;
      - in the result, remove the caller from `received` and append it to `pending`;
      - leave everything else as it is.
    - In `golden_single_flight_compared_at_its_floor`:
      - for each case take `want = expected_events(&id)` and `want_result = expected(&id, "result.json")`;
      - when `pair_key_callers(case)` is non-empty, pass both through `pair_key_reshape` and insert `PAIR_KEY_DELTA`
        into a `BTreeSet` of applied deltas;
      - compare `events` and `result` against them, keeping the two existing messages;
      - after the loop, assert the applied set equals the key set of `golden_dir().join("deltas.json")`, with the
        message `applied deltas against deltas.json`;
      - leave the floor and MANIFEST assertions as they are.
    - Add `#[test] fn the_single_flight_deltas_file_records_the_pair_key()` and `#[test] fn
      two_pairs_with_one_joined_text_lead_two_flights_through_the_flight_ops()` as `<behavior>` says. Put the second
      next to `the_flight_ops_drive_the_same_table_with_fixed_replies` and build its ctx the same way (`FunnelRig`,
      `ctx_over`, `GateHooks::new(facts_json(), None)`, `settle_tasks`).
    - Module doc:
      - replace "`golden/single_flight/deltas.json` is empty" with a clause saying it holds one delta, named in the
        list;
      - add a bullet after the last bullet (dtb's `save-upload-sends-no-first-done`): `flight-key-is-the-runner-and-
        app-name-pair` (`golden/single_flight/deltas.json`, quick 261128-dte). The table keys by the pair, so the
        colon case's second caller leads and stays pending, and the event `key` stays the recorded text as a label;
      - in the first paragraph's list of Rust-only tests, after "two keys", add "and two pairs that join to one text".
    - Do not change `SINGLE_FLIGHT_FLOOR`, `replay`, `to_driver_vocabulary`, `expected_events` or any other test.

    `src/funnel/flights.rs`:
    - Add a private `type FlightKey = (String, String);`, documented as (runner, app name).
    - `Inner.entries` becomes `Mutex<HashMap<FlightKey, Entry>>`, `Inner::release` takes `key: &FlightKey`, and
      `FlightGuard.key` is a `FlightKey`.
    - Move the key function out of `impl LaunchFlights` to a private module-level fn beside `lock`, building the
      pair: `fn key_of(runner: &str, app_name: &str) -> FlightKey`, documented as the pair the table keys by.
      There is no public joined-string key any more; its only callers outside the module were the two test-driver
      call sites changed above.
    - `enter` and `wait` key through it (a bare `key_of(..)` call). `begin_owned`, `end`, `release_owned_by_sidecar`, `len`, the serial check
      and `FlightJoin` are unchanged.
    - In the unit tests:
      - `a_late_release_never_removes_a_newer_entry` removes `&key_of("nile", "gamma")`;
      - its comment and its assertions are unchanged;
      - delete `the_key_is_the_runner_and_the_app_name_joined_by_a_colon` and add
        `a_colon_in_a_name_never_makes_two_pairs_one_flight` as `<behavior>` says, using `lead`, `join`, `Shutdown`
        and `json!`, as the neighbouring tests do.
    - Module doc:
      - rewrite the paragraph on lines 4-5 to say the table keys a flight by the pair (runner, app name), never a
        joined text (quick 261128-dte);
      - say the TS key `<runner>:<appName>` let runner `a` with app `b:c` and runner `a:b` with app `c` share one
        flight, and that the sidecar op admits a colon in either name;
      - in the "Not only the funnel" paragraph, change "keyed by a plain runner string, so the Steam launch dispatch
        can lead `steam:<appId>`" to say it takes a plain runner string, so the Steam launch dispatch can lead the
        pair (`steam`, appId).
    - Touch nothing in `lib.rs`, `ctx.rs` or `run.rs`. Their calls pass `(runner, app_name)` already and compile
      unchanged.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch` before the checks.

    If the colon case replays differently from the reshaped expectation, stop and report the difference in SUMMARY.
    The same applies if any other case changes. Do not edit a recorded fixture to make it pass.

    Commit once, staging only the three paths:
    - `git add` the three paths.
    - `git commit -m "fix(quick-261128-dte): the launch single-flight table keys a flight by the (runner, app name) pair, recorded in golden/single_flight/deltas.json" -m "<body>" -- <the three paths>`.
    - The body has three bullets:
      - flights: `FlightKey` pair in the table and the guard. The joined-text key is gone, so runner `a` with app
        `b:c` and runner `a:b` with app `c` are two flights;
      - golden: `golden/single_flight/deltas.json` records `flight-key-is-the-runner-and-app-name-pair`, and the
        replay compares the colon case's second caller as a leader. Recorded fixtures are untouched;
      - tests: the unit test and the op-level test pin two flights; the deltas-file test pins the one case.
    - End the message with the Co-Authored-By trailer from the session's attribution reminder.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib flights::   # passed count, 0 failed [PRE=6 @a832fa684, measured first EXPECT==PRE GUARD MUTATION: make key_of build the colon text again (a_colon_in_a_name_never_makes_two_pairs_one_flight fails)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test single_flight   # passed count, 0 failed [PRE=13, measured first EXPECT==PRE+2 GUARD MUTATION: make key_of build the colon text again (the floor test and the op-level test fail); delete the key from deltas.json (the floor test and the deltas-file test fail)]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test funnel   # passed count, 0 failed: the funnel's own joins are unchanged [PRE measured first, after dtd EXPECT==PRE]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib funnel::   # passed count, 0 failed [PRE measured first, 22 @a832fa684 EXPECT==PRE]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @a832fa684]</automated>
    <automated>f=src-tauri/crates/gamelib-launch/src/funnel/flights.rs; printf '%s %s %s\n' "$(grep -c 'HashMap<FlightKey, Entry>' $f)" "$(grep -v '^[[:space:]]*//' $f | grep -c 'pub fn key_of')" "$(grep -v '^[[:space:]]*//' $f | grep -c '{runner}:{app_name}')"   # pair-keyed map, no public key fn, no colon format in code [HEAD="0 1 1" EXPECT=="1 0 0" @a832fa684 GUARD MUTATION: restore the public key fn]</automated>
    <automated>f=src-tauri/crates/gamelib-launch/tests/single_flight.rs; printf '%s %s %s\n' "$(grep -c 'LaunchFlights::key_of' $f)" "$(grep -c 'fn recorded_key(' $f)" "$(grep -c 'PAIR_KEY_DELTA' $f)"   # the driver labels events itself and the delta is named [HEAD="2 0 0" EXPECT: first==0, second==1, third>=3 @a832fa684]</automated>
    <automated>node -e "const d=JSON.parse(require('fs').readFileSync('src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json','utf8'));const k='flight-key-is-the-runner-and-app-name-pair';console.log(Object.keys(d).length, typeof d[k], String(d[k]).startsWith('quick 261128-dte:'))"   # valid JSON, one key, the reason's prefix [HEAD="0 undefined false" EXPECT=="1 string true" @a832fa684]</automated>
    <automated>sha=$(git log -1 --format=%H --grep='quick-261128-dte' -- src-tauri/crates/gamelib-launch/src/funnel/flights.rs) && test -n "$sha" && fx=$(git show --name-only --format= "$sha" -- src-tauri/crates/gamelib-launch/tests/fixtures) && all=$(git show --name-only --format= "$sha") && untracked=$(git ls-files --others --exclude-standard src-tauri/crates/gamelib-launch/tests/fixtures) && test "$fx" = "src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json" && test "$(printf '%s\n' "$all" | wc -l)" -eq 3 && test -z "$untracked"   # exit status: the commit holds exactly the three paths, deltas.json the only fixture, nothing added [HEAD=1 EXPECT==0 @a832fa684 GUARD MUTATION: edit the colon case's note in cases.json]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/funnel/flights.rs src-tauri/crates/gamelib-launch/tests/single_flight.rs src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (two .rs files with no parser, deltas.json ignored), so no npx prettier --check is written; cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @a832fa684 GUARD MUTATION: add src/backend/launchrust/flights.ts to the list]</automated>
  </verify>
  <done>
    - The table keys a flight by the (runner, app name) pair. Runner `a` with app `b:c` and runner `a:b` with app
      `c` lead two flights, in the table and over the sidecar ops. The same pair still joins.
    - The 24 golden single_flight cases replay. `flight-key-is-the-runner-and-app-name-pair` is documented and
      applied to its one case, and no recorded fixture is edited.
    - `--lib flights::` is PRE and `--test single_flight` PRE+2 passed. `--test funnel`, `--lib funnel::`, clippy
      and rustfmt are unchanged.
    - PRE and RED (the three named tests failing, the rest passing) are recorded in SUMMARY. One commit holds
      exactly the three paths.
  </done>
</task>

<task type="auto">
  <name>Task 2: Close the todo with its Resolution, refresh the graph</name>
  <files>.planning/todos/completed/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md (27 lines)
    - .planning/todos/completed/2026-11-25-gog-dummy-install-copies-to-an-empty-path-when-winepath-answers-nothing.md, its `## Resolution` section only (quick a20's, the shape to follow: a `## Resolution (quick <id>, <date>)` heading, then bold-lead paragraphs in plain prose)
  </read_first>
  <action>
    - Run `git mv .planning/todos/pending/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md .planning/todos/completed/`.
      Use `git mv`, not a copy and a delete.
    - Leave the frontmatter alone. `completed/` is exempt from the todo gate, and the three triage keys are already
      present.
    - Append `## Resolution (quick 261128-dte, 2026-11-28)`, in the plain prose of the sibling completed todos.
      Cover:
      - **Cause.** `LaunchFlights` keyed its table by the joined text `<runner>:<appName>`, as the TS
        `launchSingleFlight.ts` had. The sidecar ops `launch_flight_begin` / `launch_flight_wait` admit a colon in
        either name (`run_id` refuses only `/`, `\` and control characters), so the collision could be reached over
        the op, not only by a future runner name.
      - **Change.** The table, the release and the guard key by a private `FlightKey` pair (runner, app name), and
        the public joined-text key function is gone. The funnel, the op handlers and the serial, abandoned,
        shutdown and sidecar-EOF behaviour are unchanged.
      - **Golden.**
        - `golden/single_flight/deltas.json` records `flight-key-is-the-runner-and-app-name-pair`, its first delta.
        - The replay compares the colon case's second caller as a leader that stays pending. The event `key` stays
          the recorded text as a label, and no recorded file is edited.
        - The floor test now checks that the applied deltas equal the documented ones.
        - `a_colon_in_a_name_never_makes_two_pairs_one_flight`, `two_pairs_with_one_joined_text_lead_two_flights_through_the_flight_ops`
          and `the_single_flight_deltas_file_records_the_pair_key` pin it.
      - **TS side and `files:`.**
        - `src/backend/launchSingleFlight.ts` was deleted in 88.3-18 (`115270e4e`).
        - The shim `src/backend/launchrust/flights.ts` already sends `{ runner, appName }` as two fields. Its
          `runner:appName` text is wording and a log label, so nothing on the TS side changes.
      - **Verified.** The counts from Task 1 (`--lib flights::` PRE, `--test single_flight` PRE+2, `--test funnel`
        and `--lib funnel::` unchanged, clippy and rustfmt clean) and Task 1's commit sha.
    - Name no user path.
    - Run `graphify update .` (CLAUDE.md: after modifying code). `graphify-out/` is gitignored, so nothing from it is
      staged.
    - Commit only the rename:
      `git commit -m "docs(quick-261128-dte): close the launch flight colon-key todo" -m "<one line>" -- .planning/todos/pending/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md .planning/todos/completed/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md`.
      End the message with the Co-Authored-By trailer from the session's attribution reminder.
    - Leave PLAN, SUMMARY and STATE to the quick workflow's own docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md && test ! -e .planning/todos/pending/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md   # exit status [HEAD=1 EXPECT==0 @a832fa684]</automated>
    <automated>grep -c '^## Resolution (quick 261128-dte, 2026-11-28)$' .planning/todos/completed/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md   # the file is absent at HEAD [HEAD=error:2 EXPECT==1 @a832fa684]</automated>
    <automated>grep -c 'FlightKey\|flight-key-is-the-runner-and-app-name-pair\|115270e4e' .planning/todos/completed/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md   # the Resolution names the pair type, the delta and the TS deletion [HEAD=error:2 EXPECT>=3 @a832fa684]</automated>
    <automated>s=$(git log -1 --format=%s -- .planning/todos/completed/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md) && printf '%s\n' "$s" | grep -c '^docs(quick-261128-dte)'   # the rename is committed; git's status is captured before the grep [HEAD=0 EXPECT==1 @a832fa684]</automated>
    <automated>pnpm -s planning-gates   # gates passed of 12; the todo gate covers pending/ only [HEAD=12 EXPECT==12 @a832fa684]</automated>
    Formatter: the only path written is under `.planning/` and is prettier-ignored (`{"ignored":true,"inferredParser":null}`, measured on the completed path), so no `npx prettier --check` is written. It would be a green that proves nothing.
  </verify>
  <done>
    - The todo is in `.planning/todos/completed/`, moved by `git mv` with its history kept.
    - Its Resolution records the cause (reachable over the op), the pair key, the golden delta, the three tests,
      the TS decision and the `files:` note.
    - The rename is committed alone. Planning gates pass 12 of 12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| sidecar -> `launch_flight_begin` / `launch_flight_wait` / `launch_flight_end` | Runner and app name strings from the Node sidecar, admitted by `run_id`, colons included |
| funnel Play -> `LaunchFlights::enter` | A `RunnerName` from the closed set and an app name from the renderer |
| recorded golden -> replay | The 24 recorded `golden/single_flight` cases are the only record of the deleted TS table, and a delta reshapes one |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-dte-01 | Spoofing | a pair whose joined text matches another game's key joins that game's flight and answers with its result | medium | mitigate | `FlightKey` is the (runner, app name) pair in `entries`, `release` and `FlightGuard`. The unit test and the op-level test assert two leaders and that each waiter gets its own leader's value |
| T-dte-02 | Denial of Service | a second Play suppressed by joining an unrelated launch, so the game never starts | low | mitigate | The same pair key. The op-level test asserts the second pair answers `{lead}`, not `{join: true}` |
| T-dte-03 | Tampering | the recorded goldens | medium | mitigate | Only `deltas.json` changes, with a reason. The commit gate proves no `expected/`, `cases.json` or `MANIFEST.json` byte moved. The floor test proves the delta is applied and documented, and the deltas-file test pins the one case it applies to |
| T-dte-04 | Tampering | a release removing another flight's entry | low | mitigate | The serial check is unchanged and now compares under the pair key. `a_late_release_never_removes_a_newer_entry` still passes, removing its entry by the pair |
| T-dte-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded, and `Cargo.lock` is untouched, so there is no legitimacy gate to run |
</threat_model>

<verification>
- Task 1's battery is green on this host:
  - `--lib flights::` PRE passed, `--test single_flight` PRE+2 passed, and the 24-case replay among them;
  - `--test funnel` and `--lib funnel::` at their PRE counts;
  - clippy `-D warnings` and `cargo fmt --check` exit 0;
  - the table is pair-keyed, with no public joined-text key and no colon format in code;
  - `deltas.json` is valid with one key, the only fixture changed, in a three-path commit.
- PRE and RED were observed before the implementation and are recorded in SUMMARY.
- Task 2's battery: the todo has moved and holds its Resolution, the rename is committed, and the planning gates pass
  12 of 12.
- Nothing is owed to CI alone: `tests/single_flight.rs` and the `flights.rs` unit tests have no cfg gate.
</verification>

<success_criteria>
- Two launches whose runner and app name join to the same text are two flights, in the table and over the sidecar
  ops. The same game pressed twice still joins one launch.
- The 24 golden single_flight cases replay. The one changed outcome is a documented delta, and no recorded fixture
  is edited.
- The todo is in `.planning/todos/completed/` with a Resolution section.
</success_criteria>

<output>
Create `.planning/quick/261128-dte-fix-the-todo-at-planning-todos-pending-2026-11-28-launch-fli/261128-dte-SUMMARY.md` when done.
</output>
