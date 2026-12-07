---
phase: quick-261203-nwz
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/prepare/launch.rs
  - src-tauri/crates/gamelib-launch/tests/golden_launch.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_launch/deltas.json
  - .planning/todos/pending/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md
  - .planning/todos/completed/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md
files_deleted:
  - .planning/todos/pending/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md
autonomous: true

must_haves:
  truths:
    - "When a game's anti-cheat info has an empty anticheats list (AreWeAntiCheatYet gives a status but names no anti-cheat), prepare_launch writes no 'Anticheats:' text into its game log. In its place it writes the same empty info entry ({level: info, parts: [['']]}) that a game with no list writes, so every later entry keeps its position"
    - "The rule is on the text: the Anticheats line is written only when the list is truthy AND its JavaScript String() text is non-empty, so [''] and [null] are treated like []. A named list still writes 'Anticheats: Easy Anti-Cheat,BattlEye' followed by the two newlines, exactly as recorded. The 'Anticheat Status:' line is unchanged in every case"
    - "golden/prepare_launch replays all 582 cases. A new documented delta, anticheat-empty-list-no-line, is used by exactly the 68 recorded cases whose input holds anticheats: [] and by no other case. Every other entry is compared as recorded, and no expected/ file is edited"
    - "A test that runs on every OS (so it runs on this Windows machine too) applies the replay's own swap function to the recordings. It pins the delta's reach: 68 swaps, each in a case whose input list is empty, and no 'Anticheats: ' entry with an empty value left afterwards"
    - "The todo exists only under .planning/todos/completed/, with its frontmatter intact and a Resolution section that records the decision"
  artifacts:
    - path: "src-tauri/crates/gamelib-launch/src/prepare/launch.rs"
      provides: "the non-empty-text rule for the Anticheats line, with unit tests for [], [''], [null], a named list and no info"
      contains: "261203-nwz"
    - path: "src-tauri/crates/gamelib-launch/tests/golden_launch.rs"
      provides: "the swap function, its use in replay_case, the sixth entry of DELTAS and the cross-platform recordings test"
      contains: "anticheat-empty-list-no-line"
    - path: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_launch/deltas.json"
      provides: "the documented delta with its reason"
      contains: "anticheat-empty-list-no-line"
    - path: ".planning/todos/completed/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution"
  key_links:
    - from: "prepare/launch.rs prepare_launch"
      to: "the anticheats log entry"
      via: "js_truthy, then js_to_string, then a non-empty filter before the format of 'Anticheats: {text}\\n\\n'"
      pattern: "Anticheats: "
    - from: "golden_launch.rs replay_case"
      to: "swap_empty_anticheat_entries"
      via: "applied to want_log before the log comparison, and marks EMPTY_ANTICHEAT_DELTA used"
      pattern: "swap_empty_anticheat_entries"
    - from: "golden_launch.rs DELTAS"
      to: "golden/prepare_launch/deltas.json"
      via: "the delta id is listed in both, and every_golden_prepare_launch_case_replays asserts it was used"
      pattern: "EMPTY_ANTICHEAT_DELTA"
---

<objective>
Close the todo `2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none` (severity minor). The
per-game launch log writes a line that reads `Anticheats: ` with nothing after it, followed by two blank lines, for any
game the AreWeAntiCheatYet data lists with a status but an empty `anticheats` list.

**Where the defect lives now.** The todo names `src/backend/launcher.ts:793`. That file no longer exists: the Rust
port deleted it. The same logic lives in `src-tauri/crates/gamelib-launch/src/prepare/launch.rs`, `prepare_launch`,
around `:291-301`. It filters `anticheat.get("anticheats")` with `js_truthy`, and an empty JSON array is truthy there, as
it was in TS. It then formats `Anticheats: {js_to_string(list)}\n\n`, and `js_to_string([])` is `""`. No TypeScript copy
of the line remains: a grep of `src/` for `Anticheats:` finds none. `writeLaunchLog` in `src/backend/launchAdapters.ts`
only writes the entries Rust returns.

**The fix follows the todo's own instruction:** decide whether an empty list should write the line, in one deliberate
change recorded in `golden/prepare_launch/deltas.json`. The Rust prepare step already replays that golden
(`tests/golden_launch.rs`, `every_golden_prepare_launch_case_replays`, 582 cases).

**The decision (recorded here, in `deltas.json` and in the todo's Resolution):** an empty list writes no `Anticheats:`
text. The rule is on the text, not just on the array: the line is written only when the value is truthy AND its
`String()` text is non-empty. Otherwise the entry is the same empty info entry, `{level: "info", parts: [[""]]}`, that
the 372 no-info cases and the 73 status-only cases already write. Reasons:

- The todo calls the missing-entry case "fine". An empty list names no anti-cheat, so it says what a missing list says,
  and it gets the same entry.
- Keeping one entry (not dropping it) keeps the number and position of log entries the same for every case. The only
  golden change is then the text of 68 entries.
- The `Anticheat Status: <status>` line still records that the game is listed.

Alternative considered and not adopted: the game page's Anticheat panel (`src/frontend/components/UI/Anticheat/index.tsx:75-77`)
shows `Anticheat removed` for an empty list. The log line does not adopt that wording. It reports what the data names,
and an empty list names nothing. Inferring "removed" would add a claim to a diagnostic log that the data itself does not
make.

Measured at planning (HEAD `2a8385417`) over the 582 recorded `input.json` files: anti-cheat info `null` 372,
`{"status":"Working"}` 73, `{"status":"Supported","anticheats":[]}` 68, and
`{"status":"Broken","anticheats":["Easy Anti-Cheat","BattlEye"]}` 69. No recording holds `[""]` or `[null]`. So the
text rule changes exactly the 68 empty-list cases. Their `log.json` holds
`{"level":"info","parts":[["Anticheats: \n\n"]]}` where the new code writes `{"level":"info","parts":[[""]]}`.

Purpose: the per-game log loses a noisy, contentless line that a user uploads with a bug report. Nothing else changes.

Output: the rule plus unit tests in `launch.rs`; in `golden_launch.rs`, the replay swap with its documented delta and a
cross-platform test of the delta's reach; the `deltas.json` entry; and the todo moved to `completed/` with a Resolution.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/STATE.md
@.planning/todos/pending/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md

Where things are (verified 2026-12-03 against main `2a8385417`):

- `src-tauri/crates/gamelib-launch/src/prepare/launch.rs` (658 lines):
  - `:107` `pub struct LogEntry { pub level: &'static str, pub parts: Vec<Value> }`, which is Serialize. `info(parts)` is at `:158`.
  - `:162-172` `js_to_string`, which is JavaScript `String()`: an array is joined with `,`, and a null element is empty.
  - `:291-301` the two anti-cheat entries. The status entry is `info(vec![json!(<text or "">)])`, and parts is a bare string. The anticheats entry is `info(vec![json!([<text or "">])])`, and parts is a one-element array, so the no-list entry serialises as `{"level":"info","parts":[[""]]}`.
  - `:324-332` after the wrapper check, a non-Linux platform returns `success: true` with the log as it is. So on `Platform::Mac`, with settings `{}`, the anticheats entry is the LAST log entry, and the status entry is the one before it.
  - `:435` `mod tests`. `:457-471` `an_anticheat_value_is_stringified_as_javascript_does`, whose comment at `:463` reads "The recorded quirk: an empty list is truthy and prints an empty value."
  - `:588-612` `prepare_on(platform, settings)` builds `ScriptedPrepareDeps` (its `pub anticheat: Value` defaults to `Value::Null`; `deps.rs:766`). It runs `prepare_launch` on a current-thread runtime.
- `src-tauri/crates/gamelib-launch/tests/golden_launch.rs` (about 2330 lines; read only the line ranges named here):
  - `:1-42` the module docs, whose "Documented differences" list is at `:23-37`.
  - `:44` `#![cfg_attr(not(unix), allow(dead_code, unused_imports))]`.
  - `:96-127` the galaxy-delta consts and `is_galaxy_skip_pair`. Mirror this pattern: the test keeps its own copy of each literal, and a pure, uncfg'd helper is used by both the replay and a cross-platform test.
  - `:169` `struct Used(BTreeSet<&'static str>)`.
  - `:700-728` `replay_case`. It inserts `discord-rpc-dropped` at `:704`, reads `want_log` at `:722`, and compares it to `got_log` at `:726-728`.
  - `:877-883` `const DELTAS: [&str; 5]`.
  - `:885-940` `every_golden_prepare_launch_case_replays`, which is `#[cfg(unix)]`.
  - `:1071-1075` the non-unix skip printer.
  - `:2280-2323` `the_prepare_wine_deltas_file_records_the_galaxy_dummy_skip`: the cross-platform recordings test to mirror.
- `golden/prepare_launch/`: `cases.json` (582 entries, each `{id, os, runner, spec}`), `MANIFEST.json` `{count: 582, floor: 582}`, and `expected/<id>/{input,log,result,...}.json`. `input.json["anticheat"]` is what `ScriptedPrepareDeps.anticheat` answers (`golden_launch.rs:680`).
- `golden/prepare_launch/deltas.json` today is a JSON object with one key, `discord-rpc-dropped`, a 2-space-indented one-line reason string. Its siblings (`check_wine`, `epic_status`, `prepare_wine`) use the same `{ "<id>": "<reason>" }` shape, with keys in alphabetical order.
- The prepare_launch replay is `#[cfg(unix)]`, so it is SKIPPED on this Windows machine and runs only on CI's `rust-test` ubuntu-latest and macos-latest legs (`.github/workflows/rust-test.yml`, matrix windows/macos/ubuntu). The cross-platform recordings test and the lib unit tests are the local proof.
- Prettier visibility (probed with `npx prettier --file-info` on 2026-12-03):
  - `*.rs`: `"ignored": false` but `"inferredParser": null`. Prettier has no parser for these files, so they are checked with `cargo fmt`.
  - `deltas.json` and both todo paths: `"ignored": true`. A prettier check there would be vacuous, so it is omitted, and those files are hand-matched to their corpus.
- Toolchains: stable and `1.99.1` (the CI clippy ratchet's pin). Prior quick tasks ran `cargo test -p gamelib-launch` on this machine (261128-t6t, 261129-cn8).
- Pre-existing unrelated changes are in the main working tree: `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`, `src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs` and `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`. Never stage them. Stage explicit paths only, never `git add -A` or `git add .`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1 (tracer): an empty anti-cheat list writes no Anticheats text, end to end from prepare_launch through the golden replay, with the documented delta</name>
  <files>src-tauri/crates/gamelib-launch/src/prepare/launch.rs, src-tauri/crates/gamelib-launch/tests/golden_launch.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_launch/deltas.json</files>
  <behavior>
    - anti-cheat info `{"status":"Supported","anticheats":[]}` on Platform::Mac with settings `{}`: the last log entry serialises to `{"level":"info","parts":[[""]]}`, and the one before it to `{"level":"info","parts":["Anticheat Status: Supported"]}`
    - `{"status":"Supported","anticheats":[""]}` and `{"status":"Supported","anticheats":[null]}`: the same empty last entry (the rule is on the text)
    - `{"status":"Broken","anticheats":["Easy Anti-Cheat","BattlEye"]}`: the last entry is `{"level":"info","parts":[["Anticheats: Easy Anti-Cheat,BattlEye\n\n"]]}`, unchanged
    - anti-cheat info `null`: the last entry is `{"level":"info","parts":[[""]]}`, unchanged, and it equals the empty-list entry
    - the swap helper over the 582 recordings: exactly 68 swaps, each the only swap in its case, each in a case whose `input.json` `anticheat.anticheats` is `[]`, every such case swapped, and afterwards no entry anywhere whose text starts with `Anticheats: ` and has only whitespace after it
  </behavior>
  <action>
Before editing, take a Windows baseline. Run `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch -p gamelib-launch-cli --no-fail-fast` once on the untouched tree and note any test that already fails. Those failures are pre-existing: do not fix them, and list them in the SUMMARY.

1. RED, in `launch.rs` `mod tests`. Factor the body of `prepare_on` into `prepare_with(platform, settings, anticheat: Value) -> PrepareLaunchReply`, which also sets `deps.anticheat = anticheat`. `prepare_on` then calls `prepare_with(platform, settings, Value::Null)`, so the three existing gamescope and wrapper tests are untouched.
   - Add a small helper that takes a reply and returns its last two log entries as `serde_json::Value`s.
   - Add `an_empty_anticheat_list_writes_the_same_empty_entry_as_no_list`, on `Platform::Mac` with `json!({})`. It covers `[]`, `[""]` and `[null]` (each with `"status":"Supported"`) and the `Value::Null` info. For each, assert:
     - the last entry is `json!({"level": "info", "parts": [[""]]})`;
     - for the three lists, the entry before it is `json!({"level": "info", "parts": ["Anticheat Status: Supported"]})`.
   - Add `a_named_anticheat_list_still_writes_its_line`, which asserts the recorded `Easy Anti-Cheat,BattlEye` entry exactly (with the trailing two newlines).
   - Run the verify filter. The empty-list test must FAIL at HEAD, with the last entry being `Anticheats: \n\n`. Note the failure for the SUMMARY.

2. GREEN, in `prepare_launch` (`:297-301`), per this plan's decision. Keep the `js_truthy` filter, because `false` and `0` must still write nothing. Then map the value through `js_to_string`, and keep only a non-empty text. Format `Anticheats: {text}\n\n` from that text, and write `String::new()` otherwise. The entry keeps the same `info(vec![json!([...])])` shape, so a skipped line is byte-for-byte the no-list entry.
   - Put a short comment above it. It should say: an empty list, or one whose text is empty, writes the same empty entry as no list, because the TS wrote `Anticheats: ` with nothing after it. Cite quick 261203-nwz and the delta id `anticheat-empty-list-no-line` in `golden/prepare_launch/deltas.json`.
   - Update the `:463` comment in `an_anticheat_value_is_stringified_as_javascript_does`. It should no longer call the empty text a recorded quirk. It should say that an empty list's text is empty, and that this is why `prepare_launch` writes no Anticheats text for it (quick 261203-nwz). Keep that test's assertions as they are.

3. The replay delta, in `golden_launch.rs`. Follow the galaxy pattern at `:96-127` and `:2280-2323`. Nothing new is `#[cfg(unix)]`.
   - Next to the galaxy consts, add `EMPTY_ANTICHEAT_DELTA: &str = "anticheat-empty-list-no-line"`, which is the test's own copy of the literal. Also add `RECORDED_EMPTY_ANTICHEATS: &str = "Anticheats: \n\n"` and `EMPTY_ANTICHEAT_CASES: usize = 68`. Give each const a one-line doc.
   - Add `fn swap_empty_anticheat_entries(log: &mut Value) -> usize`. For each element of the log array whose `level` is `"info"` and whose `parts` equals `json!([[RECORDED_EMPTY_ANTICHEATS]])`, replace `parts` with `json!([[""]])`. Return the number replaced. Its doc should say what the TS recorded, what Rust writes and why. Name quick 261203-nwz.
   - In `replay_case` (`:722`), make `want_log` mutable. Call the swap on it before the comparison, and insert `EMPTY_ANTICHEAT_DELTA` into `used` when the swap count is above 0.
   - Change `DELTAS` to `[&str; 6]` and add `EMPTY_ANTICHEAT_DELTA`.
   - Add a bullet to the module docs' "Documented differences" list, after the `discord-rpc-dropped` one. It reads: `anticheat-empty-list-no-line` (`golden/prepare_launch/deltas.json`, quick 261203-nwz): the 68 recorded empty-list cases hold `Anticheats: ` with nothing after it, and the replay compares the empty entry Rust writes in their place.
   - Add a test that runs on every OS: `the_prepare_launch_deltas_file_records_the_empty_anticheat_list`. Its doc says it reads the recordings and never the op. It checks:
     - `deltas.json`'s key set is exactly `EMPTY_ANTICHEAT_DELTA` and `discord-rpc-dropped`;
     - the new reason starts with `quick 261203-nwz:` and does not contain `<HOME>`;
     - for every case in `cases.json`, apply the swap to its `log.json` and read `input.json["anticheat"]["anticheats"]`. A case whose list is an empty array must swap exactly 1 entry, and every other case must swap 0;
     - the total is `EMPTY_ANTICHEAT_CASES`;
     - after the swap, no entry of any log has a part (or nested part) string that starts with `Anticheats: ` and has only whitespace after it. A small recursive check over `parts` is enough.
   Before pinning 68, re-measure it from the recordings, for example by counting the `input.json` files whose anticheats list is empty. If the number differs from 68, use the measured number and say so in the SUMMARY.

4. `deltas.json`: add the key `anticheat-empty-list-no-line` BEFORE `discord-rpc-dropped` (alphabetical order). Match the file's 2-space indentation and its one-line reason string. Edit no file under `expected/`: the TS oracle is gone, and the deltas are the record. The reason opens `quick 261203-nwz:` and says:
   - what the TS did: it logged `Anticheats: ${info.anticheats}` whenever the list was truthy, and an empty array is truthy, so a game listed with a status and no named anti-cheat got a line reading `Anticheats: ` with nothing after it, followed by blank lines;
   - what Rust does now: it writes the Anticheats text only when the list's `String()` text is non-empty, and otherwise the same empty info entry a game with no list writes, so the entry count and positions are unchanged and the status line still records the listing;
   - that the 68 recorded empty-list cases are compared against that empty entry, and every other entry as recorded;
   - that the game page shows `Anticheat removed` for an empty list, and the log does not adopt that wording because it reports only what the data names.

5. GREEN check: run every verify command below. Then run `graphify update .` (the code changed; AST-only, no API cost).

Commit only the three files of this task, by explicit path: `fix(quick-261203-nwz): an empty anti-cheat list writes no Anticheats line in the game log`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib -- prepare::launch::tests</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_launch</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch -p gamelib-launch-cli --no-fail-fast</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch -- --check</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings</automated>
    <automated>node -e "const d=require('./src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_launch/deltas.json');const k=Object.keys(d);if(k.join()!=='anticheat-empty-list-no-line,discord-rpc-dropped'||!d[k[0]].startsWith('quick 261203-nwz:'))process.exit(1)"</automated>
    No prettier check in this task: the two `.rs` files have no prettier parser (`--file-info` gives `"inferredParser": null`) and are checked by `cargo fmt`, and `deltas.json` is prettier-ignored (`"ignored": true`), so a check over it would be vacuous. It is hand-matched to its 2-space, key-sorted corpus.

    On this Windows machine, `golden_launch` runs the new recordings test and prints the skip for the `#[cfg(unix)]` prepare_launch replay. The replay itself is owed to CI's `rust-test` ubuntu-latest and macos-latest legs, and the SUMMARY says so. The local evidence that it will pass is two facts together: the unit test shows Rust writes `{"level":"info","parts":[[""]]}` for `[]`, and the recordings test shows the swap turns exactly the 68 recorded entries into that same value.

    The full-crate run must show no failure outside the baseline taken before editing. If clippy flags only lines this task did not touch, run the same command on the baseline tree before treating the finding as new.
  </verify>
  <done>Both new lib tests pass, and the empty-list one was seen failing at HEAD first. `the_prepare_launch_deltas_file_records_the_empty_anticheat_list` passes with 68 swaps. `DELTAS` has 6 entries, and `replay_case` applies the swap and marks the delta used. `deltas.json` has the two keys, and the new reason opens with the quick id. The full gamelib-launch and gamelib-launch-cli run adds no failure to the baseline. fmt and clippy (1.99.1, `-D warnings`) are clean. No `expected/` file changed. `graphify update .` ran. One commit, staging only the three paths.</done>
</task>

<task type="auto">
  <name>Task 2: move the todo to completed with a Resolution that records the decision</name>
  <files>.planning/todos/pending/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md, .planning/todos/completed/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md</files>
  <action>
1. `git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/`, keeping the same file name. Do not use `git checkout -- <file>` to undo anything: this repo's husky post-checkout hook runs `pnpm install`.

2. Keep the frontmatter and the Problem and Solution sections byte-for-byte. Append `## Resolution (2026-12-03)`, matching the shape of the recent completed todos (for example `2026-12-03-steam-conflict-scan-skips-a-sibling-manifest-with-no-appid.md`): one opening line, then bullets, wrapped near 120 columns. The opening line is "Closed by quick 261203-nwz (commit <Task 1's short hash>)." The bullets cover:
   - **Where it lived.** `src/backend/launcher.ts` was deleted by the Rust port. The line was in `gamelib-launch` `src/prepare/launch.rs`, `prepare_launch`, which kept the TS truthiness test.
   - **The decision.** The text rule, the empty entry kept so positions do not change, the status line unchanged, and why the game page's `Anticheat removed` wording was not adopted.
   - **The delta.** `anticheat-empty-list-no-line` in `golden/prepare_launch/deltas.json`, swapped by `swap_empty_anticheat_entries` in `replay_case`, used by exactly the 68 recorded empty-list cases. `expected/` is untouched.
   - **The evidence.**
     - The RED failure at HEAD.
     - The lib test counts after the change.
     - The recordings test's 68.
     - The full-crate result against the baseline.
     - The unix replay owed to CI's rust-test Linux and macOS legs. If it has already run green, write its result instead.

3. Run `pnpm planning-gates` (the todo gate scopes `pending/` only, so this proves the move left `pending/` valid).

Commit only the two todo paths, by explicit path (the `git mv` staged both; add the edited completed file): `docs(quick-261203-nwz): close the empty Anticheats log line todo`.
  </action>
  <verify>
    <automated>test ! -e .planning/todos/pending/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md && grep -c "^## Resolution (2026-12-03)" .planning/todos/completed/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md && grep -c "^severity: minor$" .planning/todos/completed/2026-11-25-prepare-launch-logs-an-empty-anticheats-line-for-a-game-with-none.md</automated>
    <automated>pnpm planning-gates</automated>
    No prettier check in this task: both todo paths are under `.planning/`, which is prettier-ignored (`--file-info` gives `"ignored": true`), so a check would be vacuous. The file is hand-matched to the `completed/` corpus.
  </verify>
  <done>The todo exists only under `completed/`, with its frontmatter, Problem and Solution unchanged and a Resolution naming the commit, the decision, the delta and the evidence. `pnpm planning-gates` is green. One commit, staging only the two todo paths.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| AreWeAntiCheatYet data -> anti-cheat lookup -> prepare_launch | a downloaded data file whose entry for a game sets the status and the `anticheats` list |
| prepare_launch log -> per-game log file | the text a user uploads with a bug report |
| golden recordings -> replay comparison | a documented delta decides what the replay stops comparing as recorded |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-nwz-01 | Tampering | `prepare_launch` anticheats entry | low | mitigate | The change only drops text: an empty text writes the existing no-list entry, and a non-empty text is formatted exactly as before. No new value from the data reaches the log. The `js_truthy` filter stays, so `false` and `0` still write nothing. Pinned by the two lib tests |
| T-nwz-02 | Repudiation | `swap_empty_anticheat_entries` in the replay | low | mitigate | The delta matches only the exact recorded `[["Anticheats: \n\n"]]` info entry. The cross-platform recordings test pins its reach to 68 swaps, each in a case whose input list is empty, so the delta cannot quietly mask a different regression in another entry. `DELTAS` asserts that the delta is used |
| T-nwz-03 | Information disclosure | per-game log | low | accept | No new field is logged; one contentless line is removed |
| T-nwz-SC | Tampering | npm/pip/cargo installs | low | accept | This plan installs no package and adds no dependency, so there is nothing for the legitimacy gate to check |
</threat_model>

<verification>
- `cargo test -p gamelib-launch --lib -- prepare::launch::tests`: the two new tests pass, and the existing five still pass.
- `cargo test -p gamelib-launch --test golden_launch`: the recordings test passes. On Windows, the unix replay prints its skip. On CI's Linux and macOS legs, `every_golden_prepare_launch_case_replays` compares all 582 cases with the new delta used.
- Full `gamelib-launch` and `gamelib-launch-cli` run: no failure outside the pre-edit baseline.
- `cargo fmt --check` and clippy 1.99.1 `-D warnings` are clean for `gamelib-launch`.
- `pnpm planning-gates` is green, and the todo is only under `completed/`.
</verification>

<success_criteria>
- A game listed with a status and an empty anti-cheat list no longer gets an `Anticheats: ` line with nothing after it in its launch log. A named list still logs as before.
- The golden records the change as one documented delta used by exactly the 68 empty-list cases, with no `expected/` edits.
- Two commits: the fix (three paths) and the todo move (two paths). None of the pre-existing unrelated working-tree changes is staged.
</success_criteria>

<output>
Create `.planning/quick/261203-nwz-fix-the-todo-at-planning-todos-pending-2026-11-25-prepare-la/261203-nwz-SUMMARY.md` when done
</output>
