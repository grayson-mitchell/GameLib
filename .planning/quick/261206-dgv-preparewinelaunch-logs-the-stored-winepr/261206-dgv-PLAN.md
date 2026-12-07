---
phase: quick-261206-dgv
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs
  - src/backend/launchAdapters.ts
  - src/backend/__tests__/launchAdapters.test.ts
  - src/backend/launchrust/prepare.ts
  - src/common/types/sidecarTransport.ts
  - src-tauri/crates/gamelib-launch/tests/golden_launch.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json
  - .planning/todos/completed/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md
files_deleted:
  - .planning/todos/pending/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md (moved to completed/)
autonomous: true
requirements:
  - "quick:261206-dgv"

estimate:
  tokens: 90000
  raw_tokens: 90000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "`prepare_wine_begin`'s reply names the folder that gained the game: a new `updatedFolder` object `{ path, crossoverBottle? }`, present exactly when `prefixUpdated` is true and absent from the JSON otherwise. `path` is the folder whose `installed_games` was written; `crossoverBottle` is the bottle's name, present only on macOS with a CrossOver wine (where that folder is the bottle folder `whoami --verbose` reported)"
    - "The adapter's app-log line (`logInfo`, `LogPrefix.Backend`) is built from `updatedFolder`, never from the launch settings' prefix: `Created/Updated Wineprefix at <path>` for a wine prefix (text unchanged) and `Updated CrossOver bottle \"<name>\" at <path>` for a CrossOver bottle. \"Created\" is dropped for the bottle because the step never creates one: the bottle-exists check precedes it and `verify_wine_prefix` returns early for a CrossOver wine"
    - "A begin reply with `prefixUpdated: true` and a missing or malformed `updatedFolder` makes `prepareWineLaunch` throw a `prepareWineLaunch:` error before the store-setup hook runs and before the finish call"
    - "`prefixUpdated` and the finish step's contract are unchanged; no IPC schema changes (the begin reply is opaque `unknown` on the TS side)"
    - "Every recorded golden fixture stays byte-identical. The 42 recorded `prepare_wine` cases whose begin trace holds the TS's `Created/Updated Wineprefix at <winePrefix>` line after a `whoami` that reported a bottle folder are replayed with the bottle line, derived from each recording's own `--bottle` argument and reported folder, under a new `crossover-bottle-line-names-the-bottle` delta in `golden/prepare_wine/deltas.json` whose reason opens with `quick 261206-dgv:`. The replay's DELTAS goes from 11 to 12"
    - "The pending todo `2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md` is moved to `completed/` by `git mv`, with a `## Resolution (quick 261206-dgv, 2026-12-06)` section"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs
      provides: "`UpdatedFolder` and the reply's `updated_folder`, set from the folder `installed_games::update` wrote when it answered true; updated module doc; new unit tests"
      contains: "updated_folder"
    - path: src/backend/launchAdapters.ts
      provides: "the app-log line from the reply's `updatedFolder`, with the CrossOver bottle wording, and a narrowing that throws on a malformed folder"
      contains: "Updated CrossOver bottle"
    - path: src-tauri/crates/gamelib-launch/tests/golden_launch.rs
      provides: "`CROSSOVER_BOTTLE_LINE_DELTA`, `CROSSOVER_BOTTLE_LINE_CASES` (42), `recorded_bottle_line`, the replay's got-line from `reply.updated_folder`, DELTAS 12, and a platform-independent deltas test"
      contains: "crossover-bottle-line-names-the-bottle"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json
      provides: "three delta records: the two existing ones unchanged and the new one"
      contains: "quick 261206-dgv:"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs
      to: src/backend/launchAdapters.ts
      via: "the begin reply's `updatedFolder` (serde camelCase of `updated_folder`, `crossover_bottle`), read by `prepareWineLaunch` when `prefixUpdated` is true"
      pattern: "updatedFolder"
    - from: src-tauri/crates/gamelib-launch/tests/golden_launch.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/expected
      via: "`recorded_bottle_line(&begin)` swaps the recorded prefix line for the bottle line in `expected_of` and counts 42 cases"
      pattern: "recorded_bottle_line\\("
---

<objective>
Fix the wrong path and kind in the "Created/Updated Wineprefix at" app-log line on a macOS CrossOver launch. When the game's wine is CrossOver, the folder whose `installed_games` gains the game is the bottle folder (`deps.crossover_bottle_folder`, read from `whoami --verbose`), but the adapter names the stored wine prefix, which CrossOver never uses and the step never creates.

Chosen fix: Rust is the source of truth. The begin reply gains `updatedFolder { path, crossoverBottle? }`, the folder it actually wrote. The adapter builds its line from that: the prefix line keeps its text, and the bottle line reads `Updated CrossOver bottle "<name>" at <folder>`. The golden replay records the change as a deliberate delta. No recording is edited. The pending todo that describes this bug is closed.

Purpose: per the project rule "fix as you go" (memory: parity-quirk todo rule regretted), the TS quirk the 88.1-03 golden kept (D-20) is fixed now. Its todo already asked for this exact shape: "Log the folder that was written, in the Rust begin op and the golden together, as one deliberate change recorded in `deltas.json`."
Output: the Rust reply field, the adapter line, the golden delta, and the todo moved to completed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md (header only)
@.planning/todos/pending/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md

Code facts, verified at planning time (HEAD `2cabd4c7c`):
- `src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs:212-229`: `prefix_or_bottle_folder` is `view.wine_prefix`, replaced on macOS with a CrossOver wine by `deps.crossover_bottle_folder(view.clone()).await`. `installed_games::update(folder, app)` answers `Ok(true)` when it wrote the game in, and that is `prefix_updated`. The reply struct is `PrepareWineBeginReply` (L67-78); `failed()` is at L81; the test helper `stopped()` is at L380.
- `gamelib-wine/src/wine_cmd/prefix.rs:56-64`: `verify_wine_prefix` returns at once for `WineKind::Crossover`, so on a CrossOver launch nothing is created at the stored prefix. CrossOver wines are discovered only on macOS (`gamelib-wine/src/discovery/mac.rs`).
- `src/backend/launchAdapters.ts:250-260`: when `prefixUpdated` is true, the adapter calls `logInfo(['Created/Updated Wineprefix at', <the launch settings' prefix>], LogPrefix.Backend)` and then awaits `hooks.prepareLaunch`. The logger joins array parts with one space (`src/backend/logger/stringifyLogValue.ts:16`).
- The begin reply goes to TS whole (`gamelib-launch/src/lib.rs:218`, `serde_json::to_value(reply)`). TS types it as `unknown` (`src/backend/launchrust/prepare.ts:54`). `src/common/types/ipc/rustInvoke.ts` schemas only the args, so no contract regeneration is needed.
- Golden replay (`src-tauri/crates/gamelib-launch/tests/golden_launch.rs`, `#[cfg(unix)] mod wine_begin_replay` from L1369; this host is darwin, so it runs here): `expected_of` (L1659) captures the recorded `Created/Updated Wineprefix at ` backend-log line at L1711. The got-line is built at L2149-2165 from `settings["winePrefix"]` when `reply.prefix_updated`. `DELTAS: [&str; 11]` is at L1391. The deltas-file tests are at L2530 (`the_prepare_wine_deltas_file_records_the_galaxy_dummy_skip`) and L2697 (`..._records_the_game_wine_guard`); both assert the deltas.json key set is exactly `{GALAXY_DUMMY_SKIP_DELTA, GAME_WINE_INVALID_DELTA}`. Top-level delta constants and the `is_game_wine_invalid_case` helper are at L99-209. The "Documented differences" comment, with the `adapter-writes-prefix-line` bullet, is at L1313-1330.
- Recorded fixtures: 297 `begin.json` files hold a `Created/Updated Wineprefix at` line, 42 of them CrossOver. Each of those 42 has an earlier spawn with argv `["--bottle", "<name>", "--verbose", "whoami"]` whose recorded `result.stderr` holds `WINEPREFIX = "<HOME>/bottles/<name>"` and a line feed (Bottle1 or EngineBottle). Its recorded line names `<HOME>/Games/Prefix` or `<HOME>/engine/prefix`, which is the bug. None of the 42 is in `GAME_WINE_INVALID_CASES`.
- `golden/prepare_wine/deltas.json` is prettier-ignored, uses `json.dumps(d, indent=2, ensure_ascii=False)` layout plus a trailing newline, and holds two keys, in order: `galaxy-dummy-skips-empty-winepath` then `game-wine-invalid-stops-early`. The recordings are never re-recorded: `launcher.ts` was deleted in 88.3-17 and the TS oracle in 88.1-15.
- jest has no `restoreMocks` configured. The house spy pattern is `import * as logger from 'backend/logger'` plus `jest.spyOn(logger, 'logInfo').mockImplementation(() => undefined)` (`src/backend/__tests__/appRuntime.test.ts:7-13`).
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Rust reply names the updated folder; the adapter logs it (prefix line unchanged, bottle line new)</name>
  <files>src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs, src/backend/launchAdapters.ts, src/backend/__tests__/launchAdapters.test.ts, src/backend/launchrust/prepare.ts, src/common/types/sidecarTransport.ts</files>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs (whole file, 454 lines)
    - src/backend/launchAdapters.ts lines 187-289
    - src/backend/__tests__/launchAdapters.test.ts lines 216-400 (the `prepareWineLaunch adapter` describe and its `setup` helper)
    - src/backend/launchrust/prepare.ts lines 45-60 and src/common/types/sidecarTransport.ts lines 1690-1700 (the doc comments that list the begin reply's shape)
  </read_first>
  <behavior>
    - Rust: a Linux begin over a seeded prefix whose `installed_games` does not list `app1` answers `prefix_updated: true` and `updated_folder: Some(UpdatedFolder { path: "<root>/Games/Prefix", crossover_bottle: None })`. Its serialized JSON has `updatedFolder: { "path": ... }` and no `crossoverBottle` key
    - Rust: the same begin when `installed_games` already lists `app1` answers `prefix_updated: false`, `updated_folder: None`, and its JSON has no `updatedFolder` key
    - Rust: `UpdatedFolder { path: "/b/Bottle1", crossover_bottle: Some("Bottle1") }` serializes to `{"path":"/b/Bottle1","crossoverBottle":"Bottle1"}`
    - Rust: the four existing tests stay green, and `stopped()` gains `updated_folder: None`
    - TS: a begin reply `prefixUpdated: true, updatedFolder: { path: '/overlaid/prefix' }` makes exactly one `logInfo` call, with `['Created/Updated Wineprefix at', '/overlaid/prefix']` and `LogPrefix.Backend`
    - TS: a begin reply `prefixUpdated: true, updatedFolder: { path: '/bottles/Bottle1', crossoverBottle: 'Bottle1' }`, with settings whose prefix is `/overlaid/prefix`, makes exactly one `logInfo` call, with `['Updated CrossOver bottle "Bottle1" at', '/bottles/Bottle1']` and `LogPrefix.Backend`. No `logInfo` argument contains `/overlaid/prefix`, and the store hook still runs before the finish call
    - TS: `prefixUpdated: true` with `updatedFolder` missing, `{ path: 1 }`, or `{ path: '/p', crossoverBottle: 2 }` rejects with `/prepareWineLaunch/`. The store hook never runs and the finish call is never made
    - TS: `prefixUpdated: false` makes no `logInfo` call, even when an `updatedFolder` is present
  </behavior>
  <action>
Rust, in `wine_begin.rs`:
- Add a public struct `UpdatedFolder` (derive Debug, Clone, PartialEq, Serialize; `#[serde(rename_all = "camelCase")]`) with `pub path: String` and `pub crossover_bottle: Option<String>`. The second field is skipped when None. Doc: the folder whose `installed_games` gained this game, either the wine prefix or, on macOS with a CrossOver wine, the bottle folder `whoami --verbose` reported, named by `crossover_bottle`.
- Add `pub updated_folder: Option<UpdatedFolder>` to `PrepareWineBeginReply`, after `prefix_updated` and skipped when None. Doc: present exactly when `prefix_updated` is true.
- Set it to None in `failed()` and in the test helper `stopped()`.
- In `prepare_wine_begin`, keep the bottle name beside the folder: None for the prefix, and `Some(view.wine_crossover_bottle.clone())` in the existing macOS CrossOver branch that swaps in `deps.crossover_bottle_folder`. When `installed_games::update` answers `Ok(true)`, set `updated_folder` to that folder plus that bottle name. When it answers `Ok(false)`, leave `updated_folder` None, and keep the error arm exactly as it is.
- Rewrite module-doc lines 15-17 to say: the app's own app-log line names a path and stays the adapter's, written when `prefixUpdated` is true from the reply's `updatedFolder` — `Created/Updated Wineprefix at <prefix>` for a wine prefix, `Updated CrossOver bottle "<name>" at <folder>` for a CrossOver bottle (quick 261206-dgv; the TS named the stored prefix, which CrossOver never uses).
- Add the three Rust behaviors above as tests in the existing `mod tests`. Extend `begin_on` (or add a sibling helper beside it) so a test can pre-seed `installed_games` with `["app1"]` in the prefix and read back the fake-home root for the expected path. Do not change what the four existing tests assert.

TS, in `launchAdapters.ts`:
- In `prepareWineLaunch`, when `prefixUpdated` is true and before the log line and the hook, narrow `beginReply.updatedFolder` with a small local helper in the file's settle style, for example `settleUpdatedFolder(value)` returning `{ path: string; crossoverBottle?: string }`. It accepts only a record with a string `path` and a `crossoverBottle` that is absent or a string. Anything else throws `new Error('prepareWineLaunch: updatedFolder was not a folder')`.
- Build the line from the result. With no bottle, the parts are `'Created/Updated Wineprefix at'` and the path. With a bottle, they are one template string `Updated CrossOver bottle "<name>" at` and the path, still through `logInfo(..., LogPrefix.Backend)`. The line no longer reads the launch settings' prefix key at all. Add one comment saying the folder is the one Rust wrote, the CrossOver bottle on macOS (quick 261206-dgv). The hook call and everything after it are unchanged.
- Update the doc comments in `src/backend/launchrust/prepare.ts` (near L51) and `src/common/types/sidecarTransport.ts` (near L1694) that list the begin reply's shape so they include `updatedFolder?` (the folder that gained the game, with the CrossOver bottle's name). These are comment-only edits.

TS tests, in `launchAdapters.test.ts`, inside the `prepareWineLaunch adapter` describe:
- Spy on `logInfo` with the house pattern and restore it in `afterEach`.
- Add `updatedFolder: { path: '/overlaid/prefix' }` to the first test's begin reply and assert the prefix line.
- Add a CrossOver bottle test, a malformed-folder test (one setup per bad shape, asserting no `hook:` event and no finish `rust:` event), and a `logInfo`-not-called assertion in the existing "runs no hook" test.

Reversibility: `reversible`, a log line and an additive reply field.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib prepare::wine_begin:: 2>&1 | grep -E "^test result|FAILED|panicked" | tail -5   # passed count, 0 failed [HEAD=4 EXPECT>=7 @2cabd4c7c]</automated>
    <automated>pnpm exec jest --runTestsByPath src/backend/__tests__/launchAdapters.test.ts 2>&1 | grep -E "^Tests:|✕" | tail -5   # passed count, 0 failed [HEAD=45 EXPECT>=47 @2cabd4c7c]</automated>
    <automated>set -o pipefail; pnpm codecheck 2>&1 | tail -5   # exit status (pipefail keeps tsc's status through tail) [HEAD=0 EXPECT==0 @2cabd4c7c GUARD MUTATION: type settleUpdatedFolder's returned path as number]</automated>
    <automated>grep -v '^[[:space:]]*//\|^[[:space:]]*\*' src/backend/launchAdapters.ts | grep -c 'launchSettings.winePrefix'   # code lines that read the settings' prefix for the line [HEAD=1 EXPECT==0 @2cabd4c7c]</automated>
    <automated>grep -c 'Updated CrossOver bottle' src/backend/launchAdapters.ts src/backend/__tests__/launchAdapters.test.ts   # each file >=1 [HEAD=0,0 EXPECT>=1,>=1 @2cabd4c7c]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/prepare/wine_begin.rs | grep -c 'updated_folder'   # struct field, failed(), the set, stopped(), tests [HEAD=0 EXPECT>=5 @2cabd4c7c]</automated>
    <automated>set -o pipefail; cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings 2>&1 | tail -5   # exit status [HEAD=0 EXPECT==0 @2cabd4c7c GUARD MUTATION: add an unused local binding in prepare_wine_begin]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter (prettier has no parser for .rs) [HEAD=0 EXPECT==0 @2cabd4c7c GUARD MUTATION: join two statements of prepare_wine_begin on one line]</automated>
    <automated>npx prettier --check src/backend/launchAdapters.ts src/backend/__tests__/launchAdapters.test.ts src/backend/launchrust/prepare.ts src/common/types/sidecarTransport.ts   # exit status; all four report "ignored": false with the typescript parser [HEAD=0 EXPECT==0 @2cabd4c7c GUARD MUTATION: double-indent one line of settleUpdatedFolder]</automated>
  </verify>
  <done>The begin reply carries `updatedFolder` exactly when `prefixUpdated` is true. The adapter's line names that folder, with the bottle wording for CrossOver, and never the settings' prefix. A malformed folder throws before the hook. Rust and TS tests, codecheck, clippy, rustfmt and prettier all pass. The golden replay is not touched yet: it still builds its line from the settings, so it stays green.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Golden replay builds the line from the reply's folder; record the 42 CrossOver cases as a deliberate delta</name>
  <files>src-tauri/crates/gamelib-launch/tests/golden_launch.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json</files>
  <read_first>
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs lines 95-215 (top-level delta constants, `GAME_WINE_INVALID_CASES`, `is_game_wine_invalid_case`)
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs lines 1296-1400 (the documented-differences comment and `DELTAS`)
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs lines 1650-1750 (`Expected`, `expected_of`)
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs lines 2140-2170 (the prefix-line comparison) and 2428-2520 (`every_golden_prepare_wine_case_replays_both_halves`)
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs lines 2525-2730 (the two deltas-file tests)
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json (two keys, one long reason string each)
  </read_first>
  <behavior>
    - Platform-independent test `the_prepare_wine_deltas_file_records_the_crossover_bottle_line`: deltas.json's key set is exactly the three delta ids. The new reason starts with `quick 261206-dgv:`, contains `42` and `Updated CrossOver bottle`, and does not contain `<HOME>`. Across every `expected/*/begin.json`, `recorded_bottle_line` is Some for exactly 42 cases, and in each one the recorded prefix line differs from `Created/Updated Wineprefix at <the reported bottle folder>` (the recorded TS bug)
    - The cfg(unix) replay passes over all 391 cases. Its got-line comes from `reply.updated_folder`. It fails a case where `reply.updated_folder.is_some() != reply.prefix_updated`, and it counts exactly 42 bottle-line swaps
    - The two existing deltas-file tests assert the three-key set and stay green otherwise
  </behavior>
  <action>
Follow the shape of the quick 261205-0ya delta (`GAME_WINE_INVALID_DELTA`) exactly. The test holds its own copies of literals and never imports production code to build an expectation, so do not call gamelib-launch's `parse_bottle_folder`.

Top level of `golden_launch.rs`, beside `GAME_WINE_INVALID_DELTA` (outside the cfg(unix) module, so the platform-independent test can use it):
- `const CROSSOVER_BOTTLE_LINE_DELTA: &str = "crossover-bottle-line-names-the-bottle";` documented as the test's own copy of the literal of `golden/prepare_wine/deltas.json` (quick 261206-dgv).
- `const CROSSOVER_BOTTLE_LINE_CASES: usize = 42;`
- `fn recorded_bottle_line(begin: &Value) -> Option<String>`. It answers Some only when the begin trace holds a `backend-log` entry whose text starts with `Created/Updated Wineprefix at `, and an earlier `spawn` entry whose argv contains `whoami` and `--bottle` followed by a name, and whose recorded `result.stderr` holds `WINEPREFIX = "` and a non-empty folder closed by `"` and a line feed. Parse that by hand, as a first match. The answer is the text `Updated CrossOver bottle "<name>" at <folder>`, kept in the recording's placeholder form (`<HOME>/bottles/Bottle1`).

Inside `mod wine_begin_replay`:
- In `expected_of`, at the recorded prefix line: keep inserting `adapter-writes-prefix-line`. When `recorded_bottle_line(begin)` is Some, set `want.prefix_line` to it and insert `CROSSOVER_BOTTLE_LINE_DELTA`. Otherwise keep the recorded text.
- Replace the got-line built from the settings' prefix. Before building it, return an Err naming the case when `reply.updated_folder.is_some() != reply.prefix_updated`. Then build the line from `reply.updated_folder`, with the path through `rig.profile.normalise_text`. With no bottle it is `Created/Updated Wineprefix at <path>`. With a bottle it is `Updated CrossOver bottle "<name>" at <path>`. Keep the existing Err message shape for a mismatch.
- `DELTAS` goes from `[&str; 11]` to `[&str; 12]`, adding `CROSSOVER_BOTTLE_LINE_DELTA`.
- In `every_golden_prepare_wine_case_replays_both_halves`, count cases whose (post game-wine-invalid swap) begin has `recorded_bottle_line(..).is_some()`, and assert the count equals `CROSSOVER_BOTTLE_LINE_CASES`, beside the existing `game_wine_invalid` assertion.
- Amend the documented-differences comment. The `adapter-writes-prefix-line` bullet now says the line is written from the reply's `updatedFolder` (not the settings' prefix). Add a bullet for `crossover-bottle-line-names-the-bottle` (`golden/prepare_wine/deltas.json`, quick 261206-dgv): the TS named the stored prefix on a CrossOver launch, Rust's reply names the bottle folder and the bottle, and the replay derives the 42 recorded lines from each recording's `--bottle` argument and reported folder.

Deltas tests:
- Add the platform-independent test from the behavior block, with no cfg, next to `the_prepare_wine_deltas_file_records_the_game_wine_guard`.
- Change the key-set assertion in both existing deltas-file tests to the three-element set.

`deltas.json`: append the key `crossover-bottle-line-names-the-bottle` last. Leave the two existing reasons byte-identical. Keep the `json.dumps(indent=2, ensure_ascii=False)` layout and the trailing newline. The reason must open `quick 261206-dgv:`, name `42`, and contain the literal `Updated CrossOver bottle "<name>" at <folder>`. It must contain no `<HOME>`. It must say that:
- On macOS with a CrossOver wine, the folder whose `installed_games` gains the game is the bottle folder `whoami --verbose` reports. The begin reply now names it (`updatedFolder`, with the bottle's name), so the adapter's app-log line reads `Updated CrossOver bottle "<name>" at <folder>`.
- The TS logged `Created/Updated Wineprefix at` with the stored prefix, a folder CrossOver never uses and the step never creates: the prefix check skips a CrossOver wine, and the bottle must already exist.
- The 42 recorded cases hold the old line, and the replay derives the bottle line from each recording's own `--bottle` argument and reported folder.
- These cases are never re-recorded (`launcher.ts` was deleted in 88.3-17 and the TS oracle in 88.1-15), so this delta is their record.

Do not edit, add or re-record any fixture under `tests/fixtures` other than `deltas.json`.

Reversibility: `reversible`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_launch 2>&1 | grep -E "^test result|FAILED|panicked" | tail -8   # passed count, 0 failed; darwin is unix, so the prepare_wine replay runs here [HEAD=9 EXPECT==10 @2cabd4c7c GUARD MUTATION: make recorded_bottle_line return None and the replay must fail on 42 cases]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_launch the_prepare_wine_deltas_file_records 2>&1 | grep -E "^test result|FAILED" | tail -3   # the three deltas-file tests [HEAD=2 EXPECT==3 @2cabd4c7c]</automated>
    <automated>grep -c 'const DELTAS: \[&str; 12\]' src-tauri/crates/gamelib-launch/tests/golden_launch.rs   # the prepare_wine DELTAS is 12 (prepare_launch's is a different array) [HEAD=0 EXPECT==1 @2cabd4c7c]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/tests/golden_launch.rs | grep -c 'recorded_bottle_line(\|CROSSOVER_BOTTLE_LINE_DELTA\|CROSSOVER_BOTTLE_LINE_CASES'   # code lines: definitions, expected_of, the count, DELTAS, the tests [HEAD=0 EXPECT>=7 @2cabd4c7c]</automated>
    <automated>python3 -I -c "import json,sys;p=sys.argv[1];t=open(p,encoding='utf-8',newline='').read();d=json.loads(t);assert t==json.dumps(d,indent=2,ensure_ascii=False)+'\n','not the sibling layout';assert list(d)==['galaxy-dummy-skips-empty-winepath','game-wine-invalid-stops-early','crossover-bottle-line-names-the-bottle'],list(d);n=d['crossover-bottle-line-names-the-bottle'];assert n.startswith('quick 261206-dgv:') and '42' in n and 'Updated CrossOver bottle' in n;assert '<HOME>' not in n;print(len(d))" src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json   # printed key count [HEAD=error:1 EXPECT==3 @2cabd4c7c]</automated>
    <automated>old=$(git show 2cabd4c7c:src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json) && printf '%s\n' "$old" | python3 -I -c "import json,sys;old=json.load(sys.stdin);new=json.load(open(sys.argv[1]));assert len(new)==len(old)+1,len(new);assert all(new[k]==old[k] for k in old);print('kept')" src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json   # one key added, the two existing reasons byte-identical; git's status is captured before the pipe [HEAD=error:1 EXPECT=kept @2cabd4c7c]</automated>
    <automated>git diff --quiet 2cabd4c7c -- src-tauri/crates/gamelib-launch/tests/fixtures ':(exclude)src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json' && test -z "$(git ls-files --others --exclude-standard src-tauri/crates/gamelib-launch/tests/fixtures)"   # exit status: no recording edited or added [HEAD=0 EXPECT==0 @2cabd4c7c GUARD MUTATION: edit one byte of named-gog-dummy-on-crossover/begin.json]</automated>
    <automated>set -o pipefail; cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings 2>&1 | tail -5   # exit status [HEAD=0 EXPECT==0 @2cabd4c7c GUARD MUTATION: add an unused local binding in recorded_bottle_line]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @2cabd4c7c GUARD MUTATION: join two statements of recorded_bottle_line on one line]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/tests/golden_launch.rs src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/deltas.json; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (a .rs with no prettier parser, a prettier-ignored fixture), so no npx prettier --check is written for this task and cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @2cabd4c7c GUARD MUTATION: add src/backend/launchAdapters.ts to the list]</automated>
  </verify>
  <done>The replay builds its line from the reply's `updatedFolder` and proves the 42 CrossOver cases now name the bottle and its folder. `deltas.json` records why. No recording changed. All golden_launch tests, clippy and rustfmt pass.</done>
</task>

<task type="auto">
  <name>Task 3: Close the pending todo with a Resolution section</name>
  <files>.planning/todos/completed/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md (25 lines)
  </read_first>
  <action>
- Move the todo with `git mv .planning/todos/pending/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md .planning/todos/completed/`.
- Append a `## Resolution (quick 261206-dgv, 2026-12-06)` section. It says that the begin reply now carries `updatedFolder { path, crossoverBottle? }` (the folder `installed_games` was written to), and that the adapter's line is built from it: `Created/Updated Wineprefix at <path>`, unchanged for a prefix, or `Updated CrossOver bottle "<name>" at <path>` for a CrossOver bottle, with "Created" dropped because the step never creates a bottle. It also says the golden records the change as the `crossover-bottle-line-names-the-bottle` delta over the 42 recorded cases, with no recording edited, and it names the Task 1 and Task 2 commit hashes.
- Leave the frontmatter as it is. `completed/` is exempt from the triage gate.
- Commit with a `docs(quick-261206-dgv):` subject, scoped with `--files` or explicit paths. Per memory, a bare `gsd commit` sweeps every dirty `.planning` file, and this tree has unrelated dirty `.planning` files.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md && test ! -e .planning/todos/pending/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md   # exit status [HEAD=1 EXPECT==0 @2cabd4c7c]</automated>
    <automated>grep -c '^## Resolution (quick 261206-dgv, 2026-12-06)$' .planning/todos/completed/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md   # the file is absent at HEAD [HEAD=error:2 EXPECT==1 @2cabd4c7c]</automated>
    <automated>grep -c 'updatedFolder\|crossover-bottle-line-names-the-bottle\|Updated CrossOver bottle' .planning/todos/completed/2026-11-25-prepare-wine-launch-logs-the-unused-prefix-for-a-crossover-bottle.md   # the Resolution names the field, the delta and the new line [HEAD=error:2 EXPECT>=3 @2cabd4c7c]</automated>
    <automated>pnpm -s planning-gates 2>&1 | tail -2   # gates passed of 12; the todo gate covers pending/ only [HEAD=12 EXPECT==12 @2cabd4c7c GUARD MUTATION: leave a copy of the todo in pending/ with its ready: line deleted]</automated>
    Formatter: the only path written is under `.planning/`, which is prettier-ignored, so no `npx prettier --check` is written here. It would be a green that proves nothing.
  </verify>
  <done>The todo is in `completed/` with a Resolution that names the fix, the delta and the commits. Planning gates show 12/12.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| begin reply -> adapter | Rust's reply (opaque `unknown` in TS) is narrowed by the adapter before use |
| adapter -> app log | The line names a folder under the user's home in `gamelib.log` |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-dgv-01 | Tampering | `prepareWineLaunch` narrowing of `updatedFolder` | low | mitigate | `settleUpdatedFolder` accepts only a string `path` and an optional string `crossoverBottle`, and throws before the hook and the finish call otherwise (Task 1 malformed-folder test) |
| T-dgv-02 | Information disclosure | app-log line | low | accept | The line already named a home-relative prefix path. It now names the bottle folder and the bottle's name, which is the same class of data in the same local log. No new sink |
| T-dgv-03 | Tampering | golden recordings | medium | mitigate | No recording is edited (git-diff gate in Task 2). The bottle line is derived from each recording's own `whoami` spawn by a test-local parser, so the code cannot fit the golden by editing it |
| T-dgv-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or added by this plan |
</threat_model>

<verification>
- Rust: `cargo test -p gamelib-launch --lib prepare::wine_begin::` and `--test golden_launch` (the cfg(unix) replay runs on this darwin host) are green. clippy with `-D warnings` and rustfmt are clean.
- TS: the `launchAdapters.test.ts` jest file and `pnpm codecheck` are green, and prettier is clean on the four TS paths written.
- No golden recording changed. `deltas.json` has three keys, and the two old reasons are byte-identical.
- Not live-verified: no CrossOver launch was run in the app. The golden replay's 42 recorded CrossOver cases stand in for it, and SUMMARY says so.
</verification>

<success_criteria>
- On a macOS CrossOver launch that adds the game to a bottle, `gamelib.log` reads `Updated CrossOver bottle "<name>" at <bottle folder>` and no longer names the stored prefix. On every other wine, the line is byte-for-byte what it was.
- The todo is closed, and the golden records the change as a deliberate delta.
</success_criteria>

<output>
Create `.planning/quick/261206-dgv-preparewinelaunch-logs-the-stored-winepr/261206-dgv-SUMMARY.md` when done
</output>
