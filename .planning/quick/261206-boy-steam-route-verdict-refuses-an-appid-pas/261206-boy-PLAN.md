---
phase: quick-261206-boy
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlaunch/src/route.rs
  - src-tauri/crates/gamelib-steamlaunch/src/ops.rs
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/golden_route.rs
  - src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/deltas.json
  - .planning/todos/pending/2026-12-05-steam-route-accepts-an-app-id-past-u32.md
  - .planning/todos/completed/2026-12-05-steam-route-accepts-an-app-id-past-u32.md
files_deleted:
  - .planning/todos/pending/2026-12-05-steam-route-accepts-an-app-id-past-u32.md
autonomous: true
requirements:
  - "todo:2026-12-05-steam-route-accepts-an-app-id-past-u32"

estimate:
  tokens: 60000
  raw_tokens: 60000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "`route::bridge_route_verdict` given a digit string that does not fit a u32 (`4294967296`, or more than ten digits) answers the fail-closed `not-eligible` verdict (`RouteVerdict::rejected()`) and reads nothing: no `steam_metadata` read, no library-entry read, no `.bridge` record read, no settings or known-fix read, no failed-this-session read, and no `steamlib_mac_arch` owner call"
    - "`4294967295` (u32::MAX) and every recorded numeric appId route exactly as before: the other 103 recorded `route` cases replay unchanged"
    - "Both callers get the guard, because it sits in the shared function: the native `getSteamBridgeRoute` channel (`src-tauri/src/steamlaunch_dispatch.rs` `bridge_route_reply`, whose decoder admits any 1 to 10 digits, so `4294967296` reaches the route today) and the steamlaunch op's `bridge-route` arm (`ops.rs`, already refused at `ops::app_id`)"
    - "One u32 appId predicate in the crate's three appId-taking op files: `route::u32_app_id`. `ops::valid_app_id` delegates to it and `play::protocol_url` calls it; no second parser is written"
    - "The two recorded overflow cases and `route/MANIFEST.json` are byte-for-byte untouched; `route/deltas.json` records the difference, and the replay derives the expected step from the recording. The TS recorder `steamLaunchRoute.oracle.test.ts` was deleted in 90.2-25 (`ec3deff1f`) and `steamLaunchPortComplete.test.ts` fails if it comes back, so the cases cannot be re-recorded"
    - "No TS change. The TS route verdict (`bridgeRouteVerdict.ts`) was deleted in 90.2-25; `NUMERIC_APP_ID` in `src/backend/storeManagers/steam/gameConstants.ts` is still live at other TS sites (bottledSteam, uninstallBottle, bridgeConfig, launchTarget, importScan, helperProcess), none of which is the route verdict"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamlaunch/src/route.rs"
      provides: "`pub fn u32_app_id`, the crate's one u32 appId predicate, and `bridge_route_verdict` refusing on it as its first statement"
      contains: "pub fn u32_app_id"
    - path: "src-tauri/crates/gamelib-steamlaunch/tests/golden_route.rs"
      provides: "the DELTAS table, `expected_case` derivation, the World read recorder, the no-read test with its live control, and the deltas.json pin test"
      contains: "261206-boy"
    - path: "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/deltas.json"
      provides: "the documented delta for the two `route--bridge-route-u32-overflow-*` cases"
      contains: "261206-boy"
    - path: ".planning/todos/completed/2026-12-05-steam-route-accepts-an-app-id-past-u32.md"
      provides: "the closed todo with a Resolution section"
      contains: "## Resolution (2026-12-06)"
  key_links:
    - from: "src-tauri/src/steamlaunch_dispatch.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/route.rs"
      via: "`bridge_route_reply` calls `route::bridge_route_verdict` (unchanged call site; the guard is inside the callee)"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/ops.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/route.rs"
      via: "`valid_app_id` delegates to `route::u32_app_id`"
    - from: "src-tauri/crates/gamelib-steamlaunch/src/play.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/src/route.rs"
      via: "`protocol_url` refuses on `route::u32_app_id`"
    - from: "src-tauri/crates/gamelib-steamlaunch/tests/golden_route.rs"
      to: "src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/deltas.json"
      via: "`DELTAS` + `expected_case` + the pin test"
---

<objective>
Fix the pending todo `.planning/todos/pending/2026-12-05-steam-route-accepts-an-app-id-past-u32.md` (90.2-01 quirk 1, filed
under D-18 by 90.2-27; this quick task is the fix D-18 deferred). `route::bridge_route_verdict` admits any run of ASCII digits, so
`4294967296` (past u32) is routed: a Windows-only metadata entry for it answers `bridge` / `pending-scan`, and even an unknown
overflow id sends a `steamlib_mac_arch` `seedKnownFix` call. Steam appIds are u32. The verdict must refuse such an id before any
read, as the Play op already does for its launch URL (T-90.2-38).

Purpose: the install dialog's route read (`getSteamBridgeRoute`, renderer input) stops reading metadata, known-fix files and the
owner for ids Steam cannot have.

Output: `route::u32_app_id` (one predicate, shared by route, ops and play), the guard in `bridge_route_verdict`, the two
overflow cases replayed as a documented delta with a no-read test, and the todo closed.

Scope, said plainly: only Rust changes. The TS route verdict was deleted in 90.2-25. Only `bridge_route_verdict` gets the
u32 guard; the digit-only predicate stays as it is at its other callers (`read_bridge_verdict`, `bottle_eligibility_verdict`,
`uninstall_route`, `update_route`, `enrich`, the shell's `steamlaunch_dispatch.rs`), each pinned by its own recordings; the enrich
overflow is its own pending todo (`2026-12-05-steam-enrich-fetches-an-app-id-past-u32.md`) and is not touched.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-05-steam-route-accepts-an-app-id-past-u32.md
@./CLAUDE.md

Conventions that apply (CLAUDE.md, `gamelib-conventions`):
- `<verify>` formatter rule: every file this plan writes was probed with `npx prettier --file-info`. The `.rs` files report
  `{ "ignored": false, "inferredParser": null }`: prettier has no parser for Rust, so a `--check` would prove nothing. Their
  formatter is `cargo fmt -p gamelib-steamlaunch --check` (exit 0 at HEAD, measured). `route/deltas.json` and both todo paths
  report `{ "ignored": true, "inferredParser": null }` (`.prettierignore` lists `src-tauri/crates/gamelib-steamlaunch/tests/fixtures`
  and `.planning`), so no prettier check is carried for them; hand-match the form of `stop/deltas.json` instead.
- Rust shutdown contract: this plan adds no spawn, task, timer, registrant or exit work. Nothing to register.
- Token economy: every cargo command below filters its output; re-run unfiltered only on a single failing test.
- The working tree has unrelated dirty files (`git status` at planning: `.planning/state.json`, `drmLaunchSetup.ts`,
  `persist_window.rs`, spike logs and more). Stage only this plan's paths, by name. Before every commit,
  `git diff --cached --name-only` must list only the paths of that commit. Never `git add -A`, never a bare gsd commit (it sweeps
  every dirty `.planning` file; only `--files` scopes it).

Measured at planning (2026-12-06, HEAD `d471d9ea2`):
- `cargo test -p gamelib-steamlaunch --test golden_route`: 5 passed; `golden route bridge-route: compared 53 floor 53`,
  `golden route: compared 105 floor 105`. About 10 s warm.
- `cargo test -p gamelib-steamlaunch` (all targets): 14 result lines, 124 passed (lib 70), 0 failed. Over 3 min cold.
- `cargo +1.99.1 clippy -j 2 -p gamelib-steamlaunch --all-targets`: no warning or error in `gamelib-steamlaunch`.
- `python3 -I .planning/todos/todo-frontmatter-gate.py`: `OK: 143 pending todo(s) ...`.
- Exactly two recorded `route` steps carry an appId past u32, both `bridge-route`, both `4294967296`, each with one
  `steamlib_mac_arch` call: `route--bridge-route-u32-overflow-windows-only` (answer `bridge` / `pending-scan`) and
  `route--bridge-route-u32-overflow-unknown-app` (answer `not-eligible`, call still made).
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The route verdict refuses an appId past u32 before any read (RED, then GREEN)</name>
  <files>src-tauri/crates/gamelib-steamlaunch/tests/golden_route.rs, src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/deltas.json, src-tauri/crates/gamelib-steamlaunch/src/route.rs</files>
  <read_first>
    - `.planning/todos/pending/2026-12-05-steam-route-accepts-an-app-id-past-u32.md` (whole, 25 lines).
    - `src-tauri/crates/gamelib-steamlaunch/src/route.rs` lines 133-141 (the digit-only predicate) and 944-997
      (`bridge_route_verdict`, its doc comment and the `log::warn!` refusal line).
    - `src-tauri/crates/gamelib-steamlaunch/src/ops.rs` lines 80-81 (`APP_ID_MAX_DIGITS`) and 235-241 (`valid_app_id`, the
      T-90.2-38 check whose rule `u32_app_id` copies).
    - `src-tauri/crates/gamelib-steamlaunch/tests/golden_stop.rs` lines 36-44 (deltas module-doc paragraph), 69-80 (`Delta`,
      `DELTAS`), 380-415 (`expected_case`) and 634-665 (the deltas.json pin test): the pattern to mirror, already in this crate.
    - `src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/stop/deltas.json` (one line of JSON: the form and tone of a reason).
    - `src-tauri/crates/gamelib-steamlaunch/tests/golden_route.rs` lines 1-60 (module doc, imports), 66-176 (`World`,
      `WorldOwner`), 180-219 (`WorldStore`), 295-310 (`LocalFixes`), 456-470 (`Replay::run` start) and 748-850 (`replay`, `one`,
      the tests). Do not read the rest.
    - The two overflow case files and `route--bridge-route-read-rejects-signed.json` under
      `src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/` (one step each).
  </read_first>
  <behavior>
    - `route--bridge-route-u32-overflow-windows-only` replays as its derived step: `result.answer` equals the recorded
      `result.answer` of `route--bridge-route-read-rejects-signed` step 0 (`route: not-eligible`, `reason: null`, ...),
      `result.metadata` is the recorded one (the seeded Windows-only entry; nothing writes it), `rust` is empty.
    - `route--bridge-route-u32-overflow-unknown-app` replays the same way, `result.metadata` null, `rust` empty.
    - During each overflow step the World records no read at all.
    - Live control: `route--row7-covered-miss-falls-to-pending-scan` replays as recorded and its step records at least one read,
      so the empty result above is not vacuous.
    - `route/deltas.json` names exactly the two overflow cases, each reason containing `261206-boy`, each a recorded case.
    - Every other recorded route case still replays as recorded (`golden route: compared 105 floor 105`).
  </behavior>
  <action>
RED first (test commit before any `src/` change):

1. Create `src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/deltas.json`: one JSON object, keys sorted, one key
per overflow case id, each value one plain-prose reason in the voice of `stop/deltas.json`. Each reason states: Quick 261206-boy;
what the TypeScript recorded (windows-only: `bridge` / `pending-scan` plus one `steamlib_mac_arch` `seedKnownFix` call;
unknown-app: `not-eligible` but the same call still made); what the Rust now does (an appId that is not a u32 in at most ten
decimal digits is refused before any read: the fail-closed `not-eligible` verdict, no `steamlib_mac_arch` call, no metadata read);
how the expectation is derived (the answer is the recorded `route--bridge-route-read-rejects-signed` answer, the `rust` list is
emptied, everything else is the recording, never edited by hand); and that `steamLaunchRoute.oracle.test.ts` was deleted in
90.2-25, so the case is never re-recorded and this delta is its record. Form: 2-space indent, trailing newline, like
`stop/deltas.json`. `load_family_in` already skips `deltas.json` and `memberReads.test.ts` only reads `route--*.json`, so neither
`MANIFEST.json` nor any case file changes.

2. In `tests/golden_route.rs`, mirroring `golden_stop.rs`:
   a. Add a module-doc paragraph on the deltas (quick 261206-boy, `route/deltas.json`, `DELTAS`, `expected_case`, the recorder
      deleted in 90.2-25).
   b. `struct Delta { id, quick }` and `const DELTAS` holding the two overflow case ids, quick `261206-boy`.
   c. `fn expected_case(mut case: GoldenCase) -> GoldenCase`: a case not in `DELTAS` is returned as is. For each overflow case,
      assert before deriving (so the delta cannot apply to a recording that does not show the quirk): exactly one step, op
      `bridge-route`, input appId `4294967296`, the recorded `rust` holds exactly one call and its channel is `steamlib_mac_arch`,
      and `emits`, `bus`, `opens`, `spawns`, `kills` are empty. Then set `step.result["answer"]` to the answer loaded from
      `route--bridge-route-read-rejects-signed` step 0 (asserting that case's `rust` is empty and its answer's `route` is
      `not-eligible`) and clear `step.rust`. Leave `result.metadata` and everything else as recorded. An id in `DELTAS` with no
      derivation panics, as in `golden_stop.rs`.
   d. Give `World` a read recorder (`reads: Mutex<Vec<String>>`), pushed with `"<method> <appId>"` by every read the World
      serves to the route: `WorldOwner::{entry, metadata, bridge_failed, running_bridged_app_id}`,
      `WorldStore::{get, keys, global_settings, game_settings, bridge_record}` and `LocalFixes::{mac_arch, drm}`. Clear it
      in `Replay::run` where `emits` is cleared. The harness's own post-step snapshot (`World::entry`) does not record.
   e. Split `replay` into `replay_case(case: &GoldenCase)` returning the problems and each step's reads, and keep `replay(case)`
      as `replay_case(&expected_case(case.clone()))`'s problems. `one`, `bridge_route_every_read_does_what_the_typescript_did` and
      `every_route_case_does_what_the_typescript_did` all go through `replay`, so the delta applies everywhere.
   f. New test `bridge_route_refuses_a_u32_overflow_app_id_before_any_read`: for each `DELTAS` id, load it, `expected_case`,
      `replay_case`; assert no problems and that every step's reads are empty (the message lists them). Then the live control on
      `route--row7-covered-miss-falls-to-pending-scan` (not a delta): no problems and step 0's reads are non-empty.
   g. New test `the_documented_route_deltas_are_exactly_those_this_replay_treats_differently`, the route copy of golden_stop's
      pin test over `route/deltas.json`.

3. Run the golden_route test (verify line 1 command) and expect RED: the new no-read test and both `every_*` tests fail on the two
overflow cases (an unrecorded `steamlib_mac_arch` call, the reads, and for windows-only the `bridge` answer), the pin test and the
three single-case tests pass: `test result: FAILED. 4 passed; 3 failed`. Copy the failing line names for the SUMMARY. Commit
`test(quick-261206-boy): ...`, staging only `tests/golden_route.rs` and `route/deltas.json`.

GREEN:

4. In `src/route.rs`, directly below the digit-only predicate, add `pub fn u32_app_id(app_id: &str) -> bool` with the rule of
`ops::valid_app_id` (non-empty, every byte an ASCII digit, at most `APP_ID_MAX_DIGITS` = 10 bytes, and `parse::<u32>()` is Ok)
and a private `APP_ID_MAX_DIGITS` const beside it. Doc it as the crate's one u32 appId predicate (T-90.2-38, T-90.2-44): no
sign, no space, at most ten digits, a value that fits a u32. Add one doc line to the digit-only predicate pointing at
`u32_app_id` for anything that must fit Steam's appId type. Do not change the digit-only predicate's body or any of its callers.

5. In `bridge_route_verdict`, make the first statement refuse on `u32_app_id` instead of the digit-only predicate: the
`app_id.as_str().filter(...)` guard stays first, before `ctx.paths.home`, the enricher and any metadata read. Change its warn line
to name the new refusal (non-string, non-numeric or past-u32 appId; keep `D-51-09` and add `T-90.2-38`), and update the doc
comment: anything but a u32 written in at most ten decimal digits answers the fail-closed `not-eligible` verdict and reads
nothing (quick 261206-boy). Do not name the old predicate anywhere inside the function body, comments included.
<!-- planner-discipline-allow: numeric_app_id -->
<!-- planner-discipline-allow: parse::<u32> -->
<!-- planner-discipline-allow: APP_ID_MAX_DIGITS -->
The two allow markers above are deliberate: the parse and the ten-digit const named here belong in `route.rs`; Task 2's
negative gates count them only in `ops.rs` and `play.rs`, code lines only (comment lines are stripped).

6. Run verify again: GREEN. Commit `fix(quick-261206-boy): ...`, staging only `src/route.rs`. End each commit message with the
attribution lines from the session's reminder.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-steamlaunch --test golden_route 2>&1 | grep -E "^test result|FAILED|panicked|golden route" | tail -40   # [HEAD="test result: ok. 5 passed" EXPECT after GREEN "test result: ok. 7 passed; 0 failed", "golden route bridge-route: compared 53 floor 53", "golden route: compared 105 floor 105"; EXPECT at the RED step "FAILED. 4 passed; 3 failed"]</automated>
    <automated>f=src-tauri/crates/gamelib-steamlaunch/src/route.rs; test "$(awk '/^pub fn bridge_route_verdict/,/^}/' $f | grep -vE '^[[:space:]]*//' | grep -c 'u32_app_id')" -ge 1 && test "$(awk '/^pub fn bridge_route_verdict/,/^}/' $f | grep -vE '^[[:space:]]*//' | grep -c 'numeric_app_id')" -eq 0 && test "$(awk '/^pub fn bottle_eligibility_verdict/,/^}/' $f | grep -vE '^[[:space:]]*//' | grep -c 'numeric_app_id')" -eq 1 && grep -vE '^[[:space:]]*//' $f | grep -q '^pub fn u32_app_id'   # [HEAD bridge_route_verdict u32_app_id=0 EXPECT>=1; HEAD its numeric_app_id=1 EXPECT==0; HEAD bottle_eligibility_verdict numeric_app_id=1 EXPECT==1 (untouched); HEAD no pub fn u32_app_id EXPECT present]</automated>
    <automated>python3 -I -c "import json;p='src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/deltas.json';t=open(p).read();d=json.loads(t);k=['route--bridge-route-u32-overflow-unknown-app','route--bridge-route-u32-overflow-windows-only'];assert sorted(d)==k,list(d);assert all('261206-boy' in d[x] and '90.2-25' in d[x] for x in k);assert t.endswith('}\n')"   # [HEAD file absent, exit 1 EXPECT exit 0]</automated>
    <automated>git diff --quiet HEAD -- src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/route--bridge-route-u32-overflow-windows-only.json src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/route--bridge-route-u32-overflow-unknown-app.json src-tauri/crates/gamelib-steamlaunch/tests/fixtures/golden/route/MANIFEST.json   # [HEAD exit 0 EXPECT exit 0]: the recordings and the manifest are untouched</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlaunch --check   # [HEAD exit 0 EXPECT exit 0]. Rust files: prettier has no parser for them (--file-info: inferredParser null), so cargo fmt is their formatter check; deltas.json is prettier-ignored (--file-info: ignored true), so no prettier check is carried</automated>
  </verify>
  <done>The two overflow cases replay as their derived steps with no read and no `steamlib_mac_arch` call; the live control reads;
the 103 other route cases replay as recorded; the recordings and manifest are untouched; a `test(...)` commit (RED) precedes the
`fix(...)` commit (GREEN).</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: One u32 appId predicate for route, ops and play</name>
  <files>src-tauri/crates/gamelib-steamlaunch/src/ops.rs, src-tauri/crates/gamelib-steamlaunch/src/play.rs, src-tauri/crates/gamelib-steamlaunch/src/route.rs</files>
  <read_first>
    - `src-tauri/crates/gamelib-steamlaunch/src/ops.rs` lines 80-81, 235-241 and 709-726 (the existing
      `an_app_id_is_a_u32_in_ascii_digits` test, which must keep passing unchanged).
    - `src-tauri/crates/gamelib-steamlaunch/src/play.rs` lines 546-560 (`protocol_url`) and 605-627 (its test).
    - `src-tauri/crates/gamelib-steamlaunch/src/route.rs` the `#[cfg(test)] mod tests` head (around line 1603) only.
  </read_first>
  <behavior>
    - `route::u32_app_id` accepts `0`, `70`, `0000000070`, `4294967295`.
    - It refuses `""`, `+70`, ` 70`, `70 `, `7a`, `-1`, a non-ASCII digit (`٣`), `4294967296`, `9999999999`, `12345678901`
      and `00000000070` (eleven digits that would fit a u32: refused by the ten-digit cap).
    - `ops::valid_app_id` answers exactly as before (its existing test is unchanged and passes).
    - `play::protocol_url` still answers the same URLs and `None` for every id in its existing bad list, plus `4294967296`.
  </behavior>
  <action>
1. In `route.rs` tests, add `route_u32_app_id_is_a_u32_in_at_most_ten_digits` asserting the behavior lists above.
2. In `ops.rs`, make `valid_app_id` a one-line delegate to `route::u32_app_id` (keep the name, the `pub`, and its doc's
   T-90.2-38 / T-90.2-44 references, plus a pointer to the shared predicate) and delete ops's `APP_ID_MAX_DIGITS` const and its doc
   line, which now live in `route.rs`. Leave `an_app_id_is_a_u32_in_ascii_digits` as it is: it is the parity proof.
3. In `play.rs`, replace `protocol_url`'s inline digit-and-parse condition with `!route::u32_app_id(app_id)`; keep the
   `log::warn!` text unchanged and mention `route::u32_app_id` in the doc. Add `4294967296` to the test's bad list. The one
   difference from the inline check, a zero-padded id of eleven or more digits that fits a u32, cannot reach `protocol_url`:
   `play::play` is called only from `ops`, after `ops::app_id` refuses anything over ten digits, and no recorded launch case holds
   one (measured: the only 11-digit recorded appId is `12345678901`, in `adoption--status-bad-appid`). Say this in the SUMMARY.
4. Run the full crate suite in the background (over 3 min cold) and wait for its notification, then clippy and fmt. Commit
   `refactor(quick-261206-boy): ...`, staging only `src/ops.rs`, `src/play.rs` and `src/route.rs`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-steamlaunch --no-fail-fast 2>&1 | grep -E "^test result|FAILED|panicked" | tail -40   # [HEAD=14 result lines, 124 passed in total (lib 70), 0 failed, measured 2026-12-06 EXPECT 14 lines, 127 passed (lib 71, golden_route 7), 0 failed]. Start with run_in_background and wait for the notification</automated>
    <automated>d=src-tauri/crates/gamelib-steamlaunch/src; test "$(grep -vE '^[[:space:]]*//' $d/ops.rs | grep -c 'parse::<u32>')" -eq 0 && test "$(grep -vE '^[[:space:]]*//' $d/play.rs | grep -c 'parse::<u32>')" -eq 0 && test "$(grep -vE '^[[:space:]]*//' $d/route.rs | grep -c 'parse::<u32>')" -eq 1 && test "$(grep -vE '^[[:space:]]*//' $d/ops.rs | grep -c 'APP_ID_MAX_DIGITS')" -eq 0 && grep -vE '^[[:space:]]*//' $d/ops.rs | grep -q 'route::u32_app_id' && grep -vE '^[[:space:]]*//' $d/play.rs | grep -q 'route::u32_app_id'   # [HEAD ops parse::<u32>=1 EXPECT==0; HEAD play parse::<u32>=1 EXPECT==0; HEAD route parse::<u32>=0 EXPECT==1; HEAD ops APP_ID_MAX_DIGITS=2 EXPECT==0; HEAD ops/play route::u32_app_id absent EXPECT present]</automated>
    <automated>cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamlaunch --all-targets --message-format=short 2>&1 | grep -E "gamelib-steamlaunch/.*(warning|error)" | head -20   # [HEAD=no output EXPECT no output]. The CI ratchet fails on a rise and on a fall</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlaunch --check   # [HEAD exit 0 EXPECT exit 0]. Rust only: no prettier parser for .rs (measured), so no prettier check</automated>
  </verify>
  <done>`route::u32_app_id` is the only u32 appId parse in route.rs, ops.rs and play.rs; ops and play call it; the full crate
suite passes with three more tests than at HEAD; clippy names nothing in the crate; fmt is clean.</done>
</task>

<task type="auto">
  <name>Task 3: Close the todo</name>
  <files>.planning/todos/pending/2026-12-05-steam-route-accepts-an-app-id-past-u32.md, .planning/todos/completed/2026-12-05-steam-route-accepts-an-app-id-past-u32.md</files>
  <read_first>
    - `.planning/todos/completed/2026-12-05-steam-stop-eperm-probe-counts-alive-then-kill-fails-as-stopped.md`, its
      `## Resolution (2026-12-05)` section only: the form.
  </read_first>
  <action>
`git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/`, same file name, frontmatter and body unchanged,
and append a section headed `## Resolution (2026-12-06)`. Plain sentences, only what was run:
- Quick 261206-boy and the `fix(...)` commit hash: `bridge_route_verdict` refuses an appId that is not a u32 in at most ten
  decimal digits as its first statement, with the fail-closed `not-eligible` verdict, before any metadata, entry, `.bridge`,
  settings or known-fix read and before any `steamlib_mac_arch` call. The native `getSteamBridgeRoute` channel, whose decoder
  admits any 1 to 10 digits, reaches the guard through `bridge_route_reply`; the op arm was already refused at `ops::app_id`.
- The shared check: `route::u32_app_id`, the rule of the Play op's T-90.2-38 check, now called by `ops::valid_app_id` and
  `play::protocol_url` (the `refactor(...)` commit hash), so the crate has one u32 appId parser in those three files.
- "Re-record": the recorder (`steamLaunchRoute.oracle.test.ts`) was deleted in 90.2-25 and its return is gated by
  `steamLaunchPortComplete.test.ts`, so the two recordings are kept as the TypeScript wrote them and `route/deltas.json` records the
  difference; the replay derives the expected step from the recording, and a new test proves no read is made, with a live control.
- TS: no change. The TS route verdict was deleted in 90.2-25; `NUMERIC_APP_ID` is still live at other TS sites, none of them the
  route verdict.
- Evidence: the RED line from Task 1, the counts after (golden_route 7 passed, crate total).
- Not done here: the digit-only predicate's other callers (bottle eligibility, uninstall, update, enrich, the shell decoders) keep
  their recorded behavior; the enrich overflow stays in its own pending todo.

Commit `docs(quick-261206-boy): ...` with only the two todo paths staged (check `git diff --cached --name-only` first).
  </action>
  <verify>
    <automated>t=2026-12-05-steam-route-accepts-an-app-id-past-u32; test ! -e ".planning/todos/pending/$t.md" && grep -q '^## Resolution (2026-12-06)' ".planning/todos/completed/$t.md" && test -e .planning/todos/pending/2026-12-05-steam-enrich-fetches-an-app-id-past-u32.md   # [HEAD exit 1 (todo still pending) EXPECT exit 0]</automated>
    <automated>python3 -I .planning/todos/todo-frontmatter-gate.py 2>&1 | tail -2   # [HEAD="OK: 143 pending todo(s)" EXPECT a line starting "OK: 142 pending todo(s)"]. Every path this task writes is under .planning/, which prettier ignores (--file-info measured: ignored true), so no prettier check</automated>
  </verify>
  <done>The todo is in `completed/` with an honest Resolution section; the triage gate passes with one fewer pending todo; the
sibling enrich todo is still pending.</done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high. No threat here is high.

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| renderer -> shell (`getSteamBridgeRoute`) | the appId is untrusted renderer input; the shell's decoder admits any 1 to 10 ASCII digits |
| route -> owner / store / filesystem | reads keyed by that appId: `steam_metadata`, the library entry, the `.bridge` record, the known-fix file `<appId>-steam.json`, the bridge bottle lookup, and the `steamlib_mac_arch` owner op |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-boy-01 | Tampering | `route::bridge_route_verdict` driving reads and an owner op for an appId Steam cannot have | medium | mitigate | `u32_app_id` guard as the function's first statement, before any read; pinned by `bridge_route_refuses_a_u32_overflow_app_id_before_any_read` (no World read, no scripted owner call) with a live control |
| T-boy-02 | Tampering | hand-editing a recorded golden so the replay passes | low | mitigate | the two overflow recordings and `MANIFEST.json` are untouched (git diff gate); the expectation is derived in `expected_case`, which first asserts the recording shows the quirk; `route/deltas.json` is pinned by its own test |
| T-boy-03 | Denial of service | the shared predicate changing which appIds ops or play accept | low | mitigate | `ops::valid_app_id` keeps its rule exactly (its unit test unchanged); play's only reachable caller is behind `ops::app_id`; full crate suite and clippy run |
| T-boy-04 | Information disclosure | the new warn line | low | accept | it names no appId, path or value, as the line it replaces |
| T-boy-SC | Tampering | package installs | low | accept | nothing is installed: no manifest and no lockfile changes |
</threat_model>

<verification>
- `cargo test -p gamelib-steamlaunch --test golden_route`: 7 passed, 0 failed; `golden route: compared 105 floor 105`.
- `cargo test -p gamelib-steamlaunch --no-fail-fast`: 0 failed; 127 passed (124 at HEAD).
- clippy (1.99.1) names nothing in `gamelib-steamlaunch`; `cargo fmt -p gamelib-steamlaunch --check` exit 0.
- Region gate: `bridge_route_verdict` refuses on `u32_app_id`; `bottle_eligibility_verdict` unchanged.
- The two overflow recordings and the route `MANIFEST.json` are untouched; `route/deltas.json` names exactly the two cases.
- Todo gate OK with 142 pending.
</verification>

<success_criteria>
- `getSteamBridgeRoute("4294967296")` (and the op arm) answers `not-eligible` with no read and no `steamlib_mac_arch` call.
- `4294967295` and every recorded numeric appId route as before.
- One u32 appId predicate (`route::u32_app_id`) shared by route, ops and play.
- No TS change; the todo is closed with a Resolution section.
</success_criteria>

<output>
Create `.planning/quick/261206-boy-steam-route-verdict-refuses-an-appid-pas/261206-boy-SUMMARY.md` when done. Include the RED
line (Task 1), the counts after, the play note from Task 2 step 3, and that only Rust changed (the TS route verdict was deleted in
90.2-25).
</output>
