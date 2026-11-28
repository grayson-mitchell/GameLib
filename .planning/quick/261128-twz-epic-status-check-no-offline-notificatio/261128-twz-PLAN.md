---
phase: quick-261128-twz
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/prepare/epic.rs
  - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json
  - .planning/todos/completed/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md
files_deleted:
  - .planning/todos/pending/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md (moved to completed/)
autonomous: true
requirements:
  - "quick:261128-twz"

estimate:
  tokens: 55000
  raw_tokens: 55000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "When the Epic status page lists no component named for the asked service (other services only, an empty `components` list, or a `components` value that is a string), `epic_service_offline` shows NO notification, logs exactly one warn line `Epic status page does not list <service name>, treating it as online for this launch/install check` and answers `false` (online). `<service name>` is `EpicService::name()` (`Epic Games Store`, `Fortnite`, `Rocket League`), a constant, never text from the response. The line carries no URL (Prohibition 1)"
    - "`check_epic_service_offline` answers `Check { offline: false, callback: Some(Callback::Unlisted) }` for that case. Every other answer is unchanged: the literal `major` is offline with `Callback::Notify`; any other status is online with no callback; a request with no response is offline with `Callback::Unreachable`; an HTTP error or an unreadable body is online with `Callback::Error`"
    - "`epic-epic-games-store-component-entry-without-name` is NOT an absent case and still notifies and answers `true`: its nameless entry is skipped and the next entry is `Epic Games Store` with status `major` (its `result.json` is `true`)"
    - "`every_golden_epic_status_case_replays` replays all 70 cases. `golden/epic_status/deltas.json` documents exactly two deltas, `epic-status-log-fixed-text` and the new `epic-status-unlisted-service-is-unknown`, and the harness fails if either is unused. The new delta rewrites exactly five cases, printed as `unlisted 5`: the four `isOffline` cases `epic-epic-games-store-component-absent`, `epic-epic-games-store-components-empty`, `epic-fortnite-component-absent` and `epic-rocket-league-component-absent`, plus the `check` case `epicServiceStatus--checkepicserviceoffline-notifies-and-returns-false-when-the-component-is-absent`"
    - "The delta fires only where the TS's own absent signature (a `false` answer together with a notification) and the case's recorded components list (no entry named the service) agree. A case where only one of them holds fails the replay, so the rule cannot hide a real regression"
    - "No recorded golden is re-recorded or hand-edited. Under `tests/fixtures/` this quick's commits touch only `golden/epic_status/deltas.json`. `tests/golden_launch.rs` and `golden/prepare_launch/deltas.json` are not edited, and `every_golden_prepare_launch_case_replays` still passes: none of its 582 cases uses an absent exchange (the only `epicStatusExchange` values are `epic-epic-games-store-network-enotfound`, `epic-epic-games-store-status-major` and `epic-epic-games-store-status-operational`)"
    - "The sibling todo `2026-11-25-epic-status-check-only-treats-the-literal-major-as-offline.md` stays pending and its behaviour (only the literal `major` is offline) is untouched"
    - "The todo `2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md` is in `.planning/todos/completed/` with a `## Resolution` section naming the change, the delta and the commits. `pnpm planning-gates` stays 12/12"
    - "Each commit is made with a pathspec (`git commit -m ... -- <paths>`), so it holds only this plan's listed paths. Nothing another session owns is staged, reverted, stashed or committed. That covers the concurrent sessions' uncommitted `gamelib-launch` edits, `.planning/STATE.md`, `.planning/state.json`, the spike logs, `.planning/debug/`, the two modified `.planning/todos/completed/` files, the untracked `.planning/quick/261128-*` directories of other tasks, `.planning/phases/100-game-page-without-the-menu/.gitkeep`, `Schedule I Free Sample.dxvk-cache` and `src-tauri/crates/gamelib-humble/tests/fixtures/recorded/real/`"
  artifacts:
    - path: "src-tauri/crates/gamelib-launch/src/prepare/epic.rs"
      provides: "the `Callback::Unlisted` variant; `Decision::Absent` maps to it; `epic_service_offline` logs the fixed warn line for it and does not notify; the updated module doc, `Callback`/`Decision` docs and fn doc; the renamed unit test"
      contains: "Callback::Unlisted"
    - path: "src-tauri/crates/gamelib-launch/tests/utils_pieces.rs"
      provides: "`UNLISTED_DELTA`, the two-way guarded rewrite in `replay_is_offline` and `replay_check`, the `unlisted` callback name, the two-delta documented/used assertions, the `unlisted N` count in the replay's println, the updated module doc"
      contains: "epic-status-unlisted-service-is-unknown"
    - path: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json"
      provides: "the second named delta with its reason"
      contains: "epic-status-unlisted-service-is-unknown"
    - path: ".planning/todos/completed/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution"
  key_links:
    - from: "src-tauri/crates/gamelib-launch/src/prepare/epic.rs"
      to: "src-tauri/crates/gamelib-launch/src/lib.rs"
      via: "the `launch_epic_service_offline` op calls `epic::epic_service_offline`, which now routes `Callback::Unlisted` to `log_warn` instead of `notify` (lib.rs is not edited)"
      pattern: "Some(Callback::Unlisted) =>"
    - from: "src-tauri/crates/gamelib-launch/tests/utils_pieces.rs"
      to: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json"
      via: "`every_golden_epic_status_case_replays` asserts the documented keys equal the harness's delta list and that every delta was used"
      pattern: "UNLISTED_DELTA"
    - from: "src-tauri/crates/gamelib-launch/src/prepare/launch.rs"
      to: "src-tauri/crates/gamelib-launch/src/prepare/epic.rs"
      via: "the prepare step consumes the check through `PrepareDeps`; `golden_launch.rs` replays it unchanged because no prepare_launch case reaches an unlisted service"
      pattern: "epic_service_offline"
---

<objective>
Stop the Epic status check from telling the user a service is offline when the status page simply does not list it.
Today `check_epic_service_offline` (`src-tauri/crates/gamelib-launch/src/prepare/epic.rs`) answers
`Decision::Absent` with `Callback::Notify` and `offline: false`, so the user sees "<service> offline" while the launch
goes ahead online. That pair was copied from the TypeScript for parity (88.1-02, D-20). The TS source,
`src/backend/utils/epicServiceStatus.ts`, was ported and deleted in 88.1-17.

Locked decision (orchestrator, planning context; cited below as LD-n):
- LD-1: an absent component means the status is UNKNOWN, not offline, so there is no notification.
- LD-2: one fixed-text warn log line, `Epic status page does not list <service>, treating it as online for this launch/install check` (Prohibition 1: fixed text, no URL; the service is named by its constant name).
- LD-3: the answer stays online (`offline: false`).
- LD-4: it is a new `Callback` variant (`Callback::Unlisted`), not an overload of `Error`.
- LD-5: a `components` value that is a string (iterable by character, `Decision::Absent` today) follows the same rule.
- LD-6: the recorded goldens are not re-recorded or hand-edited. The change is one deliberate delta in `golden/epic_status/deltas.json`, which the replay harness applies with the must-be-used check honoured.
- LD-7: the module doc, the fn doc, the unit test (renamed, with the new expectation) and the harness doc comments listing documented differences are updated.
- LD-8: the sibling literal-`major` todo is out of scope.
- LD-9: the todo is closed with a `## Resolution`.

Two facts the planner measured, which correct or extend the orchestrator's brief:
- `epic-epic-games-store-component-entry-without-name` is not an absent case. Its `result.json` is `true`: the nameless entry is skipped and `Epic Games Store` is found with status `major`, so its notification is legitimate and stays.
- The `check` op case `epicServiceStatus--checkepicserviceoffline-notifies-and-returns-false-when-the-component-is-absent` also carries the absent notify (its events are `run 0`, then `callback notify`, and its result is `[false]`). The delta has to cover it in `replay_check`.
- No prepare_launch case reaches the absent path. Only 64 of its cases use an Epic exchange, all `status-operational`, `status-major` or `network-enotfound`. So `golden_launch.rs`, its `DELTAS` list and `golden/prepare_launch/deltas.json` stay as they are. Adding the delta there would fail its own must-be-used check.

Purpose: the user is warned of an outage only when Epic reports one. An unknown status is logged for diagnosis, not shown
as a false alarm.

Output: the variant and its wiring in `epic.rs`, the delta in `deltas.json` and in the `utils_pieces.rs` harness, the
updated docs and unit test, and the source todo closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.planning/todos/pending/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md
@src-tauri/crates/gamelib-launch/src/prepare/epic.rs
@src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json

**Concurrency hazard, measured while planning (HEAD `da7a005bf`).** Other sessions are editing `gamelib-launch` in this
checkout, uncommitted:
- quick 261128-tot: `src/prepare/check_wine.rs` and `tests/utils_pieces.rs`. Its RED commit `95836a275` is in; GREEN is in flight.
- quick 261128-thg: `src/builders/gamescope.rs`, `src/prepare/launch.rs`, `src/runner/sanitize.rs`, and at times `tests/golden_launch.rs` and `golden/gamescope/*`.

The effects at that moment:
- `cargo fmt -p gamelib-launch --check` exited 1 on tot's line.
- `cargo test --test utils_pieces` failed two check_wine tests.
- `--test golden_launch` failed thg's `a_non_string_gamescope_setting_answers_the_recorded_text_case`.
- `cargo +1.99.1 clippy -p gamelib-launch --all-targets -- -D warnings` exited 101 on thg's `golden_launch.rs:928`.

None of that is this plan's. Throughout:
- `every_golden_epic_status_case_replays`, `the_status_request_is_one_json_get_and_the_offline_app_makes_none`, `every_golden_prepare_launch_case_replays` and the 7 `prepare::epic` unit tests passed.
- Clippy diagnostics pointing into `src/prepare/epic.rs` or `tests/utils_pieces.rs` numbered 0.

This plan writes `tests/utils_pieces.rs`, which tot is also writing, and a pathspec commit cannot split hunks. Hence the
precondition on Task 1.

**House rules this plan relies on:**
- `CLAUDE.md` Conventions, `<verify>` formatter row. Every path this plan writes is outside prettier: the `.rs` files have no prettier parser (`"inferredParser": null`), and `deltas.json` and the todo are prettier-ignored (`"ignored": true`). So `npx prettier --check` is deliberately omitted. The `--file-info` loop in each verify block proves the omission, and rustfmt is the formatter check for the `.rs` files.
- `deltas.json` round-trips byte for byte through Python `json.dumps(obj, indent=2, ensure_ascii=False) + "\n"`, measured. Hand-match that shape: two-space indent, one key per line, trailing newline.
- Memory "GSD commit sweeps .planning": `gsd-tools commit "msg" path` commits all dirty `.planning`. Use `git commit -m ... -- <paths>` (or gsd-tools with `--files`) for every commit.

**Interfaces the executor needs (from `epic.rs` at HEAD; no other crate matches on `Callback`):**
- The variants are `Callback::Notify`, `Callback::Unreachable` and `Callback::Error(String)`. `Check { offline: bool, callback: Option<Callback> }` derives `Debug, Clone, PartialEq, Eq`.
- In `decide(data, service) -> Option<Decision>`, `Value::String(_)` returns `Some(Decision::Absent)`, and so does the end of the loop.
- The `check_epic_service_offline` arm for `Some(Decision::Absent)` returns `Check { offline: false, callback: Some(Callback::Notify) }`. It is the only place to change the decision.
- `epic_service_offline(ctx, service) -> bool` matches `&check.callback`. It has `log_warn(ctx, &str)` and `log_error(ctx, &str)` helpers and `notify(ctx, service)`. The existing unreachable warn text is `Could not reach the Epic status page, treating Epic as offline for this launch/install check`, and the new line mirrors its wording.
- `tests/utils_pieces.rs` (epic half): `FIXED_TEXT_DELTA`, `golden_log_lines`, `golden_notifications`, `same_fixed_line`, `replay_is_offline(case, &mut BTreeSet<&'static str>)`, `failure_of`, `replay_network_level`, `callback_name` (an exhaustive match over `Callback`), `replay_check(case)`, and `every_golden_epic_status_case_replays`. The last ends by asserting `documented == {FIXED_TEXT_DELTA}` and `deltas_used == {FIXED_TEXT_DELTA}`. `RecordingLog::lines()` yields `(level, text)` with level `"warn"` for `log.warn`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: An unlisted Epic service warns once and answers online, end to end through the op and the golden replay</name>
  <files>src-tauri/crates/gamelib-launch/src/prepare/epic.rs, src-tauri/crates/gamelib-launch/tests/utils_pieces.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json</files>
  <precondition>`git status --porcelain -- src-tauri/crates/gamelib-launch` prints nothing, `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check` exits 0, and `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch` reports 0 failed. That is, the concurrent quick tasks 261128-tot and 261128-thg, and any other session, have landed their gamelib-launch edits. At planning time (HEAD da7a005bf) this is unmet. If it is unmet, do not edit anything. Wait for it with a bounded Monitor until-loop of at most 30 minutes on the porcelain check, then re-assert all three. If it is still unmet, halt and report the blocker with the porcelain output.</precondition>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/prepare/epic.rs (whole file, 415 lines at HEAD)
    - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs: the module doc (lines 1-27), the constants block through `golden_dir`, and the epic half from `golden_log_lines` through `the_status_request_is_one_json_get_and_the_offline_app_makes_none`. Find the functions by name, because the concurrent commits shift line numbers
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/expected/epic-fortnite-component-absent/events.json and result.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/expected/epicServiceStatus--checkepicserviceoffline-notifies-and-returns-false-when-the-component-is-absent/events.json and result.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/cases.json (the `call.reply` of the four absent isOffline cases and `call.runs[0].fetch.resolve` of the check case)
  </read_first>
  <behavior>
    - Unit test (renamed, LD-7): `check_epic_service_offline(Ok(data), service)` answers `Check { offline: false, callback: Some(Callback::Unlisted) }` for each of these: `{"components":[{"name":"Other","status":"major"}]}` asked for Epic Games Store; `{"components":[]}` asked for Epic Games Store; `{"components":"Epic Games Store"}` asked for Epic Games Store (LD-5, the string case); `{"components":[{"name":"Epic Games Store","status":"major"},{"name":"Rocket League","status":"major"}]}` asked for Fortnite
    - The other six `prepare::epic` unit tests are unchanged and pass. That includes `only_the_literal_major_is_offline_and_it_notifies`, so the literal-`major` rule is untouched (LD-8)
    - Golden, isOffline: each of the four absent cases answers `false`, shows no notification and logs exactly `("warn", "Epic status page does not list <name>, treating it as online for this launch/install check")`, with `<name>` the case's `call.type`
    - Golden, check: the absent check case's events compare as `run 0`, then `callback unlisted`
    - Golden, unchanged: `epic-epic-games-store-component-entry-without-name` still notifies "Epic Games Store offline" and answers `true`, and every `*-status-major` case still notifies
    - The replay prints `golden epic_status: compared 70 floor 70 unlisted 5`; `deltas.json` has exactly the two keys and both are used
  </behavior>
  <action>
Step 0 (baseline): assert the precondition, then record the measured baselines in the SUMMARY: the full-crate `cargo test` result, the fmt exit status, and the `cargo +1.99.1 clippy ... -- -D warnings` exit status.

RED: one commit, `test(quick-261128-twz): an unlisted Epic service is an unknown status, not an offline notice (RED)`. Interface first, so that RED fails at runtime and not at compile time.

(a) `epic.rs`, LD-4:
- Add a fourth variant, `Unlisted`, to `Callback`. Its doc says the status page lists no component named the service, so the status is unknown, and the caller logs one fixed-text warning and shows nothing.
- Update the enum's doc line so it lists the four outcomes.
- In `epic_service_offline`, add the match arm `Some(Callback::Unlisted) =>`. It calls `log_warn` with `format!` over `service.name()`, giving exactly `Epic status page does not list {}, treating it as online for this launch/install check` (LD-2). Do not call `notify`, and do not interpolate anything from the response, the URL or `STATUS_URL` (Prohibition 1).
- Leave the `Decision::Absent` arm of `check_epic_service_offline` returning `Callback::Notify` for this commit only.

(b) `epic.rs` tests, LD-7: rename the unit test that pins the absent case, at HEAD around line 322 directly after `only_the_literal_major_is_offline_and_it_notifies`, to `a_service_the_page_does_not_list_is_unknown_and_answers_online`. Assert the four inputs from `<behavior>`, each with a message naming the input. Keep this as ONE test, so the module's count stays 7.

(c) `deltas.json`, LD-6: keep the existing `epic-status-log-fixed-text` entry byte for byte and add the key `epic-status-unlisted-service-is-unknown` after it. Its reason is one prose string of at least 40 characters. It must say four things:
- When the status page listed no component named for the asked service, the TS showed the `<service> offline` notification and then answered online. The cases are an empty list, a renamed component, a list of other services, or a `components` string.
- Rust treats that as an unknown status. It shows no notification, logs the one fixed warning (quote the exact text, with `<service>` for the name; no URL), and still answers online.
- The result and the request are the same as the golden, and the replay drops the golden's notification for these cases and expects the warning (for the pure decision, callback `unlisted` in place of `notify`).
- The change was decided by quick 261128-twz, closing todo `2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing`.

Write it with Python `json.dumps(indent=2, ensure_ascii=False) + "\n"`, or hand-match that shape.

(d) `utils_pieces.rs` harness, LD-6:
- Add `const UNLISTED_DELTA: &str = "epic-status-unlisted-service-is-unknown";` beside `FIXED_TEXT_DELTA`, and a `const EPIC_DELTAS: [&str; 2]` holding both. A later delta, such as the sibling todo's, then adds one entry.
- Add a helper that tells whether a recorded components value lists the service: true only for an array holding an object whose `name` string equals `service.name()`.
- Add a helper that builds the expected warn line `("warn", "Epic status page does not list <name>, treating it as online for this launch/install check")`. Write the literal in the harness. Do not import it from the crate, because the oracle has to stay independent of the code under test.

In `replay_is_offline`:
- The TS absent signature is the golden result `false` with at least one golden notification. That is the only TS path that both notified and answered online.
- The recorded side is `call.reply.kind == "components"` with a components list that does not list `call.type`.
- If exactly one of the two holds, return an Err that names the case.
- If both hold, the expected notifications become empty and the expected log lines become the golden lines plus the one warn line. Insert `UNLISTED_DELTA` into `deltas_used` and count the case.
- Compare the golden lines through `same_fixed_line` exactly as today. Only those insert `FIXED_TEXT_DELTA`. Compare the appended warn line by exact equality on level and text, and the line count as golden lines plus one.

In `replay_check`:
- Take `&mut BTreeSet<&'static str>` and the counter.
- When mapping the golden events, track the most recent `run` index. A golden `callback` named `notify` whose run's golden result is `false` is the absent signature. Its recorded side is `runs[i].fetch.resolve.components` not listing the run's service (the default is Epic Games Store when `type` is missing).
- Apply the same two-way rule. When both hold, the expected callback name becomes `unlisted`, the delta is marked used and the case is counted.
- Add `Callback::Unlisted => "unlisted"` to `callback_name`. There is no TS name: this is the delta's.

In `every_golden_epic_status_case_replays`:
- Pass the set and the counter to both replays.
- Extend the println to `golden epic_status: compared {compared} floor {EPIC_STATUS_FLOOR} unlisted {unlisted}`.
- Replace the single-delta assertions. `documented` equals the `EPIC_DELTAS` set, every documented reason is longer than 40 characters, and `deltas_used` equals the `EPIC_DELTAS` set.
- Do not touch the check_wine half of the file.

Run the tests, and expect `a_service_the_page_does_not_list_is_unknown_and_answers_online` and `every_golden_epic_status_case_replays` to FAIL (`5 case(s) differ`). Then commit with `git commit -m ... -- <the three paths>`.

GREEN: one commit, `fix(quick-261128-twz): an unlisted Epic service logs one fixed warning and answers online, with no offline notice`.

(e) In `check_epic_service_offline`, make the `Some(Decision::Absent)` arm return `Check { offline: false, callback: Some(Callback::Unlisted) }` (LD-1, LD-3, LD-5). Replace its comment, which says the TS notified and answered online, with one saying the status is unknown, citing the delta name.

(f) Docs, LD-7:
- In the `epic.rs` module doc (lines 13-15 at HEAD), keep the literal-`major` quirk sentence (D-20, filed by 88.1-02) and drop the clause about an unlisted service. Add a paragraph recording the one deliberate change against the TS: an unlisted service is an unknown status, with no notification, one fixed-text warning naming the service and an online answer. Name `epic-status-unlisted-service-is-unknown` in `golden/epic_status/deltas.json` and quick 261128-twz.
- Update the `Decision::Absent` doc to say the name is missing or `components` is a string.
- Update the `epic_service_offline` doc: only a listed `major` shows the notification, and an unlisted service answers online with one fixed-text warning.
- In the `utils_pieces.rs` module doc (lines 10-13 at HEAD), replace "The one documented difference is `epic-status-log-fixed-text`" with two documented differences, each required to be used by a case. Describe the new one in a sentence: an unlisted service's notification is replaced by the fixed warn line, and the pure decision's `notify` by `unlisted`, applied only where the golden's notify-and-online signature and the recorded components list agree.
- Leave `tests/golden_launch.rs` and its doc as they are. Its documented-differences list names only what its own replay uses, and no prepare_launch case reaches an unlisted service.

Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch`. Then run the verify block, and commit with `git commit -m ... -- <the three paths>`. Before each commit, confirm that `git status --porcelain -- src-tauri/crates/gamelib-launch` lists only this task's three paths; any other path means a session started editing mid-task, so halt.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib prepare::epic 2>&1 | grep -c 'test result: ok. 7 passed'   # the module's test count stays 7 (one test renamed, none added) [HEAD=1 EXPECT==1 @da7a005bf GUARD MUTATION: split the renamed test in two, or flip the literal major to major_outage in decide]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib prepare::epic::tests::a_service_the_page_does_not_list_is_unknown_and_answers_online 2>&1 | grep -c 'test result: ok. 1 passed'   # the test does not exist at HEAD [HEAD=0 EXPECT==1 @da7a005bf GUARD MUTATION: drop the String(_) arm of decide so a components string becomes the error answer]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test utils_pieces every_golden_epic_status_case_replays -- --nocapture 2>&1 | grep -c 'golden epic_status: compared 70 floor 70 unlisted 5'   # HEAD prints the line without the count [HEAD=0 EXPECT==1 @da7a005bf GUARD MUTATION: revert the Absent arm to Callback::Notify, and the replay reports 5 case(s) differ]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test utils_pieces the_status_request_is_one_json_get_and_the_offline_app_makes_none 2>&1 | grep -c 'test result: ok. 1 passed'   # the offline app and the unreachable path are unchanged [HEAD=1 EXPECT==1 @da7a005bf GUARD MUTATION: route Callback::Unreachable through the new Unlisted warn arm]</automated>
    <automated>python3 -I -c "import json,sys; d=json.load(open(sys.argv[1])); print(sum(1 for k, v in d.items() if k in ('epic-status-log-fixed-text', 'epic-status-unlisted-service-is-unknown') and len(v) > 40) if len(d) == 2 else 0)" src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json   # both named deltas present with a reason over 40 characters, and nothing else [HEAD=0 EXPECT==2 @da7a005bf]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/prepare/epic.rs | grep -c 'Callback::Unlisted'   # decision arm, op arm, unit-test asserts [HEAD=0 EXPECT>=3 @da7a005bf]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/prepare/epic.rs | grep -c 'Epic status page does not list'   # the one format! in the op arm [HEAD=0 EXPECT==1 @da7a005bf]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/tests/utils_pieces.rs | grep -c 'UNLISTED_DELTA'   # const, both replays, the delta list [HEAD=0 EXPECT>=4 @da7a005bf]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; HEAD fails on a concurrent session's line in utils_pieces.rs, and the precondition requires 0 before this task starts [HEAD=1 EXPECT==0 @da7a005bf]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/prepare/epic.rs src-tauri/crates/gamelib-launch/tests/utils_pieces.rs src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json; do npx prettier --file-info "$p" | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0. The .rs files have no prettier parser and deltas.json is prettier-ignored, so npx prettier --check is omitted on purpose and cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @da7a005bf GUARD MUTATION: add src/backend/sidecar/sidecarRpc.ts to the list]</automated>
  </verify>
  <done>
- An absent, empty or string components list answers online, with no notification and one fixed warn line naming the service.
- The pure decision answers `Callback::Unlisted`, and every other outcome is unchanged.
- All 70 epic_status golden cases replay with the delta applied to exactly 5 of them, and both documented deltas are used.
- The RED and GREEN commits each hold exactly the three listed paths.
  </done>
</task>

<task type="auto">
  <name>Task 2: Prove the prepare-step replay and the crate are unchanged, then close the todo</name>
  <files>.planning/todos/completed/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md (moved from .planning/todos/pending/)</files>
  <read_first>
    - .planning/todos/pending/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md
    - .planning/todos/completed/2026-11-24-mac-shortcut-add-writes-into-existing-same-named-app.md (the `## Resolution` section: the house shape, with fix date, quick id and RED/GREEN shas, then what changed, the delta, tests and follow-ups)
  </read_first>
  <action>
1. Run the whole-crate gates in the verify block below:
   - `every_golden_prepare_launch_case_replays` passes, and the `epicStatusExchange` set is still the three non-absent exchanges, which is why `golden_launch.rs` and `golden/prepare_launch/deltas.json` are not edited.
   - The full `cargo test -p gamelib-launch` has 0 failed.
   - Clippy is clean.
   - Compare each against the Task 1 step-0 baseline. Any failure that was not in that baseline is this plan's to fix.

2. Move the todo with `git mv` from `.planning/todos/pending/` to `.planning/todos/completed/`. Leave its frontmatter as it is (`completed/` is exempt from the frontmatter gate). Append a `## Resolution` section in the shape of the example. It records:
   - Fixed 2026-11-28 by quick 261128-twz, with the RED and GREEN short shas.
   - An absent component is now an unknown status: no notification, the one fixed warn line quoted exactly, and an online answer. It covers a missing name, an empty list and a `components` string.
   - The decision lives in `check_epic_service_offline` as `Callback::Unlisted`, and `epic_service_offline` logs it.
   - The TS file the todo's `files:` names (`src/backend/utils/epicServiceStatus.ts`) was ported to `src-tauri/crates/gamelib-launch/src/prepare/epic.rs` and deleted in 88.1-17.
   - The delta `epic-status-unlisted-service-is-unknown` in `golden/epic_status/deltas.json` is applied by `tests/utils_pieces.rs` to exactly 5 cases (name them). It is applied only where the golden's notify-and-online signature and the recorded components list agree. No golden was re-recorded or edited.
   - `epic-epic-games-store-component-entry-without-name` was not an absent case: it finds `major`, so it still notifies.
   - No prepare_launch case reaches the path, so `golden_launch.rs` is unchanged.
   - Tests: the renamed unit test and its four inputs, and the replay's `unlisted 5`.
   - The sibling literal-`major` todo stays pending.
   - No follow-ups were filed.

3. Commit with `git commit -m "docs(quick-261128-twz): close the Epic status absent-component todo with its Resolution" -- <pending path> <completed path>`. Do not run a bare `git add -A` or `git commit -a`, and do not use gsd-tools commit without `--files`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_launch every_golden_prepare_launch_case_replays 2>&1 | grep -c 'test result: ok. 1 passed'   # the 582 prepare_launch cases replay with golden_launch.rs unedited [HEAD=1 EXPECT==1 @da7a005bf GUARD MUTATION: make the Found-major arm answer Callback::Unlisted, and the 13 status-major cases lose their notification]</automated>
    <automated>python3 -I -c "import json,glob; s={json.load(open(f)).get('epicStatusExchange') for f in glob.glob('src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_launch/expected/*/input.json')}; print(len(s & {'epic-epic-games-store-component-absent', 'epic-epic-games-store-components-empty', 'epic-fortnite-component-absent', 'epic-rocket-league-component-absent'}))"   # prepare_launch cases on an absent exchange; the only values are network-enotfound, status-major and status-operational, which is why golden_launch.rs and prepare_launch/deltas.json stay unedited [HEAD=0 EXPECT==0 @da7a005bf GUARD MUTATION: point one prepare_launch input.json at epic-fortnite-component-absent]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch 2>&1 | grep -E '^test result:' | grep -vc ' 0 failed'   # targets with a failure; HEAD fails on concurrent uncommitted check_wine and gamescope work, and the Task 1 precondition requires 0 [HEAD=2 EXPECT==0 @da7a005bf]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets --message-format=short 2>&1 | grep -E '(src/prepare/epic|tests/utils_pieces)\.rs:[0-9]+' | wc -l   # diagnostics in this plan's two files [HEAD=0 EXPECT==0 @da7a005bf GUARD MUTATION: a needless clone of the service name in the warn arm]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status; HEAD fails on a concurrent uncommitted edit at golden_launch.rs:928, so this is EXPECT==0 once the precondition holds, and if the Task 1 baseline was non-zero, no diagnostic beyond that baseline [HEAD=101 EXPECT==0 @da7a005bf]</automated>
    <automated>test ! -e .planning/todos/pending/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md && grep -c '^## Resolution' .planning/todos/completed/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md   # [HEAD: pending exists, completed absent (exit 1) EXPECT==1]</automated>
    <automated>pnpm -s planning-gates 2>&1 | grep -c '12/12 planning gates passed'   # the todo move leaves every planning gate green [HEAD=1 EXPECT==1 @da7a005bf GUARD MUTATION: drop the ready: key from a pending todo]</automated>
    <automated>L=$(git log --name-only --format= --grep='quick-261128-twz' -- src-tauri) && printf '%s\n' "$L" | sort -u | grep -c .   # distinct src-tauri paths in this quick's commits: exactly epic.rs, utils_pieces.rs, deltas.json; the git status is captured before the pipeline [HEAD=0 EXPECT==3 @da7a005bf]</automated>
    <automated>L=$(git log --name-only --format= --grep='quick-261128-twz' -- src-tauri) && printf '%s\n' "$L" | sort -u | grep -c 'tests/fixtures/'   # only golden/epic_status/deltas.json [HEAD=0 EXPECT==1 @da7a005bf GUARD MUTATION: hand-edit an absent case's events.json]</automated>
    <automated>npx prettier --file-info .planning/todos/completed/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md | grep -Ec '"ignored":[[:space:]]*true'   # the todo is prettier-ignored, so npx prettier --check is omitted on purpose and the Resolution hand-matches the example's wrap [HEAD=1 EXPECT==1 @da7a005bf GUARD MUTATION: remove .planning from .prettierignore]</automated>
  </verify>
  <done>
- The prepare-step replay passes unedited, the whole crate is green and clippy is clean in this plan's files.
- The todo is in `completed/` with its Resolution, and the planning gates are 12/12.
- This quick's commits touch exactly three `src-tauri/` paths, with `deltas.json` the only fixture.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Epic status page -> `check_epic_service_offline` | an untrusted remote JSON body decides whether the user is told a service is down |
| decision -> `gamelib.log` | a log line must be fixed text (Prohibition 1): no URL, no response text |
| recorded golden -> replay harness | the oracle of TS behaviour; an edit to it, or an over-broad delta rule, silently rewrites what "parity" means |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261128-twz-01 | Information disclosure | the new warn line in `epic_service_offline` | low | mitigate | The line is `format!` over `EpicService::name()` only, a closed three-value enum, and never interpolates the body, `STATUS_URL` or a transport message. The replay compares the exact text for all four isOffline cases (Task 1) |
| T-261128-twz-02 | Spoofing | a status page that omits a component no longer raises an alarm | low | accept | The answer was already online before this change, so the launch path is identical. Only a false "offline" notice is removed. The page is Epic's own over TLS, and a real outage reported as `major` still notifies (unchanged unit and golden cases) |
| T-261128-twz-03 | Tampering | a delta rule broad enough to hide a real regression (for example, a found-`major` case answering online) | medium | mitigate | The rewrite is two-way guarded. It applies only when the golden's notify-and-online signature and the recorded components list (service not listed) agree, and a disagreement fails the case. The count is pinned at `unlisted 5` and both deltas must be used |
| T-261128-twz-04 | Repudiation | golden provenance | low | mitigate | No recorded fixture is re-recorded or edited. A commit-scoped gate proves `deltas.json` is the only `tests/fixtures/` path in this quick's commits, and the delta carries its reason and decision source in `deltas.json` and the module docs |
| T-261128-twz-05 | Tampering | committing another session's uncommitted `gamelib-launch` hunks (tot and thg in flight) | medium | mitigate | Task 1 requires a clean `gamelib-launch` tree before any edit and re-checks it before each commit. Every commit is a pathspec commit of this plan's paths only |
| T-261128-twz-SC | Tampering | npm/pip/cargo installs | high | mitigate | No install in this plan: no dependency is added, and the commit-scoped gate shows only three `src-tauri/` paths (no `Cargo.toml` or `Cargo.lock`). No package-legitimacy checkpoint is needed |
</threat_model>

<verification>
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch`: 0 failed. This covers the 7 `prepare::epic` unit tests, `every_golden_epic_status_case_replays` printing `unlisted 5`, and `every_golden_prepare_launch_case_replays` unchanged.
- `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check` exits 0.
- `cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings` exits 0, with 0 diagnostics in `epic.rs` and `utils_pieces.rs`.
- `npx prettier --check` is omitted on purpose: every written path is either without a prettier parser (`.rs`) or prettier-ignored (`deltas.json`, `.planning/`), which `--file-info` proves.
- `pnpm planning-gates` is 12/12.
</verification>

<success_criteria>
- A user launching or installing an Epic game while the status page does not list the service sees no "offline" notification, and the launch goes online.
- `gamelib.log` holds one fixed warn line naming the service.
- A real `major` outage still notifies and goes offline.
- The deliberate change is recorded as a named, must-be-used delta in `golden/epic_status/deltas.json`, which the replay applies to exactly the five absent cases, with no recorded golden touched.
- The todo is closed with its Resolution.
</success_criteria>

<output>
Create `.planning/quick/261128-twz-epic-status-check-no-offline-notificatio/261128-twz-SUMMARY.md` when done
</output>
