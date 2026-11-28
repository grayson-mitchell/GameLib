---
phase: quick-261128-thg
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/builders/gamescope.rs
  - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs
  - src-tauri/crates/gamelib-launch/src/prepare/launch.rs
  - src-tauri/crates/gamelib-launch/tests/golden_builders.rs
  - src-tauri/crates/gamelib-launch/tests/golden_launch.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/cases.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/MANIFEST.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected/cmd-numeric-game-width/
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected/cmd-non-string-text-fields/
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected/cmd-non-boolean-switches/
  - .planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch
  - .planning/todos/pending/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md
  - .planning/todos/completed/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md
autonomous: true
requirements:
  - todo-2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare
  - 88.1-REVIEW-WR-02

estimate:
  tokens: 70000
  raw_tokens: 70000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A game whose stored gamescope group holds a number where the UI writes text (for example \"gameWidth\": 1920) gets gamescope's `-w 1920` from launch_prepare instead of a rejected prepare: the 135 recorded Linux prepare_launch cases that build a gamescope command, re-run with their size/limit text turned into numbers, their empty fields into null and their switches into 1/0, answer the recorded TS result"
    - "Every non-string form the pre-port TS accepted (a number, null, a boolean, a list or an object in a value field; any value in a switch; a non-string method or window type) builds the argv V8 recorded at 51329e5d648b308756ec03220b970dbe1edb3361: golden/gamescope replays 68 cases at floor 68"
    - "The three new golden/gamescope cases were recorded by the pre-port TS oracle, never typed: each carries recordedAt = 51329e5d648b308756ec03220b970dbe1edb3361, the scratch rig reproduced all earlier cases byte for byte before anything was copied, and the cumulative oracle edit is saved as 261128-thg-oracle-recording.patch"
    - "A non-string additionalOptions still fails the prepare, as the TS did (its shlex split threw), and the error now names the additional options"
    - "Nothing else moved: golden/builders 124, golden/prepare_launch 582 (linux 379) and golden/prepare_wine 391 replay unchanged, and the 65 earlier golden/gamescope expected files are byte-identical"
    - "The todo lives in .planning/todos/completed/ with a Resolution section, and the scratch worktree is gone"
  artifacts:
    - path: "src-tauri/crates/gamelib-launch/src/builders/gamescope.rs"
      provides: "GamescopeSettings with one lenient serde decoder per field (JS truthiness for the switches, JS String() text or no flag for the six values, string-only method and window type); unit tests for every form"
      contains: "deserialize_with"
    - path: "src-tauri/crates/gamelib-launch/src/runner/sanitize.rs"
      provides: "js_number (ECMAScript Number::toString) visible to the crate"
      contains: "pub(crate) fn js_number"
    - path: "src-tauri/crates/gamelib-launch/src/prepare/launch.rs"
      provides: "the gamescope decode's one remaining error, naming the additional options"
      contains: "the gamescope additional options are not text"
    - path: "src-tauri/crates/gamelib-launch/tests/golden_builders.rs"
      provides: "GAMESCOPE_FLOOR 68"
      contains: "const GAMESCOPE_FLOOR: usize = 68;"
    - path: "src-tauri/crates/gamelib-launch/tests/golden_launch.rs"
      provides: "a_non_string_gamescope_setting_answers_the_recorded_text_case over the shared prepare run helper"
      contains: "a_non_string_gamescope_setting_answers_the_recorded_text_case"
    - path: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/cases.json"
      provides: "68 cases, the last three carrying recordedAt"
    - path: ".planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch"
      provides: "the whole scratch edit of launchGamescope.oracle.test.ts, re-appliable at 51329e5d6"
    - path: ".planning/todos/completed/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md"
      provides: "the closed todo with its Resolution section"
  key_links:
    - from: "src-tauri/crates/gamelib-launch/src/prepare/launch.rs"
      to: "src-tauri/crates/gamelib-launch/src/builders/gamescope.rs"
      via: "serde_json::from_value::<GamescopeSettings> of the gamescope group (launch.rs ~369-373), then build_gamescope_command"
    - from: "src-tauri/crates/gamelib-launch/src/builders/gamescope.rs"
      to: "src-tauri/crates/gamelib-launch/src/runner/sanitize.rs"
      via: "crate::runner::sanitize::js_number for a number's text"
    - from: "src-tauri/crates/gamelib-launch/tests/golden_builders.rs"
      to: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/cases.json"
      via: "every_gamescope_golden_replays -> build_one -> serde decode of each build's settings"
    - from: "src-tauri/crates/gamelib-launch/tests/golden_launch.rs"
      to: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_launch/expected/"
      via: "the shared prepare run helper over an edited input.json, compared to the recorded result.json"
---

<objective>
Fix the todo `.planning/todos/pending/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md`
(88.1-REVIEW.md WR-02): `GamescopeSettings` decodes its text fields as `String` and its switches as `bool`, and
`#[serde(default)]` only covers an absent key, so a number or `null` in a hand-edited `GamesConfig/<app>.json` (for
example `"gameWidth": 1920`) fails `serde_json::from_value` and `launch_prepare` rejects the whole launch. The pre-port
TypeScript pushed the value into the argv as it was.

Purpose: a stored number or null in one gamescope field costs at most that flag, exactly as it did in the TS, and the
parity is proven against vectors the pre-port TS recorded (the 88.1-21 / 88.1-22 method), never typed by hand.

Output: per-field lenient decoders in `gamescope.rs`, three V8-recorded golden/gamescope cases (floor 65 to 68), a
prepare_launch replay over 135 recorded cases with their gamescope values made non-string, the saved oracle patch, and
the todo moved to `completed/`.

Discretion choices (the todo names string | number | null; these go further only where the TS did something defined):
- Value fields take any JSON value with JS semantics, falsy meaning no flag: the decoded field becomes `Option<String>`,
  because a truthy value whose text is empty (`[]`) still pushed its flag in the TS.
- Switches take any JSON value with JS truthiness (`null`, `0`, `1` in `enableUpscaling` failed the decode too).
- `windowType` / `upscaleMethod` keep only an actual string (the TS compared with `===`).
- `additionalOptions` stays strict: a non-string non-null value still fails, because the TS threw there as well
  (measured at planning time: the repo's `shlex` `split(1920)` throws `this.string.charAt is not a function`).
- The oracle records each argv element as its `String()` text, the text Node's spawn hands the child. Measured at
  planning time on Node 22: `spawnSync('printf', ['[%s]', 1920, 1.5, [1920,1080], {}, [], true])` printed
  `[1920][1.5][1920,1080][[object Object]][][true]`. The Rust argv is `Vec<String>`, so this is the one form both sides
  can share. Every element of the 65 earlier cases is already a string, so their recording does not change, and the
  rig proof checks that.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md
@.planning/phases/88.1-launch-builders-and-prepare-steps/88.1-22-SUMMARY.md

<interfaces>
Read these from the code, not from memory:
- `src-tauri/crates/gamelib-launch/src/builders/gamescope.rs:17-46`: `GamescopeSettings` (camelCase serde, every field `#[serde(default)]`; `additional_options: Option<String>`). `:51` `pub fn build_gamescope_command(bin: &str, settings: &GamescopeSettings, help_stderr: &str, show_mangohud: bool) -> Result<Vec<String>, ShlexError>`; the value fields are pushed at `:61-103` behind `!x.is_empty()`. Inside the crate only `gamescope.rs` reads the fields (planning grep: no other `.rs` file under `src-tauri` names them). `tests/stub_gamescope.rs:58` and `tests/golden_builders.rs:521` build the struct through serde only.
- `src-tauri/crates/gamelib-launch/src/prepare/launch.rs:347-385`: the gamescope gate (`settings_flag` = JS truthiness) and the decode `.map_err(|_| "the gamescope settings have an unexpected shape")?` at `:369-373`; doc comment of `prepare_launch` at `:185-186`.
- `src-tauri/crates/gamelib-launch/src/runner/sanitize.rs:319-357`: private `fn js_number(value: f64) -> String`, ECMAScript `Number::toString` (positional up to 21 digits, exponent form beyond and below 1e-6). `runner` and `sanitize` are already `pub mod`.
- `src-tauri/crates/gamelib-engine/src/jsutil.rs:44-52`: `pub fn js_truthy(v: &Value) -> bool` (gamelib-launch already depends on gamelib-engine).
- `src-tauri/crates/gamelib-launch/tests/golden_builders.rs`: header `:7` says "(65 cases)"; `:40-41` `GAMESCOPE_FLOOR: usize = 65`; `:520` `build_one` (decodes with `unwrap()`, so a decode failure panics the replay); `:622` `every_gamescope_golden_replays` prints `golden gamescope: compared {n} floor {floor}`; `:673` the floor/manifest test reads both slices.
- `src-tauri/crates/gamelib-launch/tests/golden_launch.rs:595-720`: `fn replay_case(case: &Value, used: &mut Used) -> Result<(), String>` (FakeHome, `scripted_runner`, `Rig::new`, `args_of`, `ScriptedPrepareDeps`, `prepare_launch`, then result/log/spawns/requests compares, `rig.replay.finish()`); `:818-870` `#[cfg(unix)] every_golden_prepare_launch_case_replays` prints `golden prepare_launch: compared 582 (linux 379) of 582 floor 582`.
- Pre-port oracle: `git show 51329e5d648b308756ec03220b970dbe1edb3361:src/backend/__tests__/oracle/launchGamescope.oracle.test.ts`. `GAMESCOPE_FLOOR = 65`; `buildOne` merges `{ ...base, ...build.settings }`; write mode rewrites cases.json, MANIFEST.json, every expected folder and resets `deltas.json` to `[]`; the census test pins 11 `gamescopeCommand--`-prefixed titled cases, so new ids must not carry that prefix. The repo's `golden/gamescope` fixtures have no diff since that commit (`git diff --stat 51329e5d6 HEAD -- .../golden/gamescope/` is empty).
- Planning-time baselines: golden/gamescope 65 cases, 0 with `recordedAt`, MANIFEST 65/65, `deltas.json` `[]`; prepare_launch has 135 Linux cases with gamescope on and a non-empty recorded `gameScopeCommand` (65 upscaling, 70 limiter, none both), and all 65 upscaling ones hold `gameWidth` "1280".
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Tracer: a numeric gameWidth, recorded from the pre-port TS, goes red then green from golden/gamescope through prepare_launch</name>
  <files>src-tauri/crates/gamelib-launch/src/builders/gamescope.rs, src-tauri/crates/gamelib-launch/src/runner/sanitize.rs, src-tauri/crates/gamelib-launch/src/prepare/launch.rs, src-tauri/crates/gamelib-launch/tests/golden_builders.rs, src-tauri/crates/gamelib-launch/tests/golden_launch.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/cases.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/MANIFEST.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected/cmd-numeric-game-width/, .planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch</files>
  <precondition>`git cat-file -e 51329e5d648b308756ec03220b970dbe1edb3361:src/backend/__tests__/oracle/launchGamescope.oracle.test.ts` succeeds, `pnpm` is on PATH, and `git worktree list` names no worktree at that commit</precondition>
  <read_first>
    - .planning/todos/pending/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md (the defect and the parity rule)
    - .planning/phases/88.1-launch-builders-and-prepare-steps/88.1-22-PLAN.md lines 150-185 (the scratch-rig, rig-proof and port steps this task repeats for the gamescope oracle)
    - src-tauri/crates/gamelib-launch/src/builders/gamescope.rs (whole file, 279 lines)
    - src-tauri/crates/gamelib-launch/src/prepare/launch.rs lines 160-200 and 340-390
    - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs lines 316-357
    - src-tauri/crates/gamelib-launch/tests/golden_builders.rs lines 1-60 and 505-705
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs lines 595-720 and 815-870
  </read_first>
  <behavior>
    - golden/gamescope `cmd-numeric-game-width` (V8-recorded): settings {enableUpscaling: true, gameWidth: 1920 as a number, gameHeight: '1080'} with the new-CLI help replays the recorded argv. Before the fix the replay panics in `build_one` decoding the number.
    - The 65 Linux prepare_launch upscaling cases, re-run with `gameWidth` turned from "1280" into the number 1280, answer their recorded result.json. Before the fix each fails with the step's shape error.
    - Unit tests in gamescope.rs `mod tests`, written before the fix and red against it:
      - A number or null in a value field becomes its text or no flag: {enableUpscaling: true, gameWidth: 1920, gameHeight: null, upscaleWidth: 0, upscaleHeight: "0"} builds `g -w 1920 -H 0 --`. The number 0 is falsy; the string "0" is not.
      - A float written with a fraction reads the way JS prints it. Decode with `serde_json::from_str` so 60.0 stays a float: {"enableLimiter": true, "fpsLimiter": 60.0, "fpsLimiterNoFocus": 1e21} builds `-r 60 -o 1e+21`. Take each expected text from `node -p` over the same literals (`String(JSON.parse("60.0"))`, `String(1e21)`) and cite that output in the SUMMARY. Do not reason it out.
      - Switches follow JS truthiness: 1, "yes" and [] turn enableLimiter on (fpsLimiter "60" gives `-r 60`); 0, null and "" leave it off.
      - Only a string selects a method or window type: upscaleMethod ["fsr"] or 1, and windowType {"type": "fullscreen"}, add no `-F`/`-U`/`-f`.
      - A non-string additionalOptions still fails the decode (1920 is an Err), and null decodes with no extra arguments.
  </behavior>
  <action>
    0. Hygiene first. Run `git status --porcelain` and keep its output for the SUMMARY. The tree carries other quick tasks' uncommitted edits, including `src-tauri/crates/gamelib-launch/tests/golden_spawn_async.rs`, `tests/golden_wine_launch.rs`, `tests/spawn_async_real.rs` and the `spawn_async` / `wine_launch` `deltas.json` fixtures in this same crate, plus `.planning/STATE.md`. Never modify, stage, restore, stash or revert any path this plan does not list. Stage by explicit path only (`git add -- <path> ...`), never `git add -A`, `git add .`, `git add -u` or `git commit -a`. Before every commit, `git diff --cached --name-only` must list only this plan's paths. Do not use `gsd-tools commit` without `--files`, because it sweeps every dirty `.planning` file. Run cargo with explicit `--test`/`--lib` targets, as the verify blocks do, so the other tasks' in-flight test files are never compiled.

    1. Build the scratch rig, the same way 88.1-21 and 88.1-22 recorded their cases. Let WT be `oracle-wt-thg` under your session scratchpad, never inside the repo. Create it with `git -c core.hooksPath=/dev/null worktree add --detach "$WT" 51329e5d648b308756ec03220b970dbe1edb3361`. The hooksPath override skips the repo's husky post-checkout (`pnpm i` plus `download-helper-binaries`), which 88.1-22 saw touch the main tree. Then run `pnpm install --frozen-lockfile` inside $WT. That is the locked set of that commit, and no new package enters. Its `prepare` script re-runs `husky install`, so afterwards confirm `git config core.hooksPath` still prints `.husky`. Do not apply the 88.1-21 or 88.1-22 patches: they edit the builders oracle, not this one.

    2. Record one case. Edit only `$WT/src/backend/__tests__/oracle/launchGamescope.oracle.test.ts`:
       (a) Give `GamescopeCase` an optional `recordedAt?: string`, as 88.1-21 did for BuilderCase.
       (b) Make `buildOne` return the builder's argv with every element that is not a string mapped through `String()`. Give it a comment saying this is the text Node's spawn hands the child (cite the planning-time printf measurement in this plan's objective), and that the earlier cases hold only strings, so their recording is unchanged.
       (c) Add a `nonStringCases()` function and append it last in `gamescopeCases()`. In this task it holds one case: id `cmd-numeric-game-width`, `recordedAt` the full 40-hex sha above, op `build`, one build with help `NEW_HELP` and settings `{ enableUpscaling: true, gameWidth: 1920, gameHeight: '1080' }` cast `as unknown as Partial<Settings>`. Do not give the id the census prefix.
       (d) Add one `it` that proves "as it was". Call `buildGameScopeCommand` directly over `{ ...base, ...that case's settings }` with `NEW_HELP`, and expect the element after `-w` to be the number 1920 (`typeof` 'number'). Then expect the recorded `result.json` answer to hold its text.
       (e) Set `GAMESCOPE_FLOOR` to 66.
       In $WT, run write mode with `GAMELIB_WRITE_ENGINE_GOLDEN=1 pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/launchGamescope.oracle.test.ts`, then compare mode with `GAMELIB_WRITE_ENGINE_GOLDEN= GAMELIB_EW_ORACLE= pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/launchGamescope.oracle.test.ts`. Both must exit 0. The oracle runs every case on a fresh fake HOME inside `withPinnedBaseEnv`. Under the two-profile rule that is isolated by default, and no real-profile arm is needed because the builder reads no profile. Save `git -C "$WT" diff -- src/backend/__tests__/oracle/launchGamescope.oracle.test.ts` to `.planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch`. Keep $WT for Task 2.

    3. Prove the rig before you copy anything. (i) Parse `$WT/src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/cases.json` with node, drop its last entry, and check that it deep-equals the repo's `cases.json` (65 cases). (ii) `diff -rq "$WT/src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected" src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected` must print exactly one line: an `Only in` line for $WT naming `cmd-numeric-game-width`. Anything else means the recreated rig, or the `String()` map, moved an earlier case. In that case stop, copy nothing, and report. Never type an expected value. If the recording cannot run, stop and report rather than derive the answer by reading the TS.

    4. Port the case and see RED. Copy $WT's `cases.json` and `MANIFEST.json` (it must read count 66, floor 66) over the repo's, and copy the `expected/cmd-numeric-game-width` folder (`result.json`, `spawns.json`). Never copy $WT's `deltas.json`, because write mode reset it. In golden_builders.rs set `GAMESCOPE_FLOOR` to 66, and change its doc comment and the header's "(65 cases)" to 66.
       In golden_launch.rs, move the run half of `replay_case` into a helper that takes the case directory and an input `Value`: FakeHome, the CrossOver wine seed, `scripted_runner` over the case's `spawns.json`, `Rig::new`, `args_of`, `ScriptedPrepareDeps` and the `prepare_launch` call. It returns the rig and the step's `Result`. `replay_case` then calls it with the unedited input and compares exactly as before, so its 582 line must not move.
       Add `#[test] #[cfg(unix)] fn a_non_string_gamescope_setting_answers_the_recorded_text_case`. It walks `cases.json` and keeps the cases whose input `os` is linux, whose `gameSettings.gamescope` has a truthy `enableUpscaling` or `enableLimiter`, and whose recorded `result.json` `gameScopeCommand` is a non-empty array. In this task it edits only the upscaling ones: their `gameWidth` decimal text becomes that JSON number. It runs the helper, requires `Ok`, and requires `reply.result_value()` to equal the recorded `result.json`. It calls `rig.replay.finish()` and requires `Ok`, collects every failure, prints `golden prepare_launch non-string gamescope: replayed {n} (upscaling {u}, limiter {l})`, and asserts there are no failures with n == 65, u == 65 and l == 0. Its doc comment states the relation: the TS handed gamescope the number's `String()` text, which is the text the string case recorded, and the V8-recorded golden/gamescope cases are the evidence.
       Write the five gamescope.rs unit tests from `<behavior>` now. Run `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_builders --test golden_launch -- --nocapture` plus the `--lib builders::gamescope` tests, and keep the RED output for the SUMMARY (golden gamescope panics on `1920`; the new prepare test fails with the step's shape error; the unit tests fail). golden_launch replays about 1000 cases and can run past 180 s, so run it in the background if it needs to. Commit RED as `test(quick-261128-thg): ...`, staging the listed fixture, test, unit-test and patch paths explicitly.

    5. Fix it (GREEN), per the discretion choices in `<objective>`. In gamescope.rs give every field except `additional_options` a `deserialize_with` decoder that reads the field as a `serde_json::Value`, and keep `#[serde(default)]` for an absent key:
       - The switches `enable_upscaling`, `enable_limiter` and `enable_force_grab_cursor` take `gamelib_engine::jsutil::js_truthy` of any value.
       - The six pushed values `game_width`, `game_height`, `upscale_width`, `upscale_height`, `fps_limiter` and `fps_limiter_no_focus` become `Option<String>`. A JS-falsy value gives `None`. Anything else gives `Some` of its JS `String()` text: a string as it is; `true` as `true`; a number via `crate::runner::sanitize::js_number` (make that fn `pub(crate)` and change nothing else about it); a list as its elements' text joined by `,`, with null elements empty; an object as `[object Object]`.
       - `window_type` and `upscale_method` keep the string when the value is a string and are empty otherwise.
       - `additional_options` is unchanged.
       `build_gamescope_command` pushes each value flag when its field is `Some`. Rewrite the struct doc comment to state the per-field rules and why `additionalOptions` stays strict.
       In launch.rs the decode can now fail only for a non-text `additionalOptions`. Change its `map_err` message to `the gamescope additional options are not text`, and rewrite the `prepare_launch` doc comment at :185-186 to name both causes of `Err` (an unterminated quote and non-text additional options, both of which the TS threw on).
       Re-run the verify. Everything must be green, and the 582, 124 and 65-plus-1 lines must be unchanged. Commit GREEN as `fix(quick-261128-thg): ...`, again by explicit path.
  </action>
  <verify>
    <automated>O=$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_builders --test golden_launch -- --nocapture 2>&1) && printf '%s\n' "$O" | grep -q 'golden gamescope: compared 66 floor 66$' && printf '%s\n' "$O" | grep -qF 'golden prepare_launch non-string gamescope: replayed 65 (upscaling 65, limiter 0)' && printf '%s\n' "$O" | grep -qF 'golden prepare_launch: compared 582 (linux 379) of 582 floor 582' && printf '%s\n' "$O" | grep -q 'golden builders: compared 124 floor 124$' && cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib builders::gamescope && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib --test golden_builders --test golden_launch -- -D warnings && rustfmt --edition 2021 --check src-tauri/crates/gamelib-launch/src/builders/gamescope.rs src-tauri/crates/gamelib-launch/src/runner/sanitize.rs src-tauri/crates/gamelib-launch/src/prepare/launch.rs src-tauri/crates/gamelib-launch/tests/golden_builders.rs src-tauri/crates/gamelib-launch/tests/golden_launch.rs && test "$(grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/builders/gamescope.rs | grep -o 'deserialize_with' | wc -l | tr -d ' ')" = 11 && grep -q '^pub(crate) fn js_number' src-tauri/crates/gamelib-launch/src/runner/sanitize.rs && grep -q 'the gamescope additional options are not text' src-tauri/crates/gamelib-launch/src/prepare/launch.rs && grep -q 'cmd-numeric-game-width' .planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch # no prettier check: the .rs files have no prettier parser (planning-time --file-info: ignored false, inferredParser null; rustfmt checks them), and the golden fixtures, the patch and .planning are prettier-ignored (--file-info: ignored true)</automated>
  </verify>
  <acceptance_criteria>
    - `const GAMESCOPE_FLOOR: usize = 66;` in golden_builders.rs [HEAD=0 EXPECT==1] (HEAD holds 65)
    - `deserialize_with` occurrences outside comment lines in gamescope.rs, counted with `grep -o` [HEAD=0 EXPECT==11] (three switches, six values, method and window type)
    - `^pub(crate) fn js_number` in sanitize.rs [HEAD=0 EXPECT==1]
    - `the gamescope additional options are not text` in launch.rs [HEAD=0 EXPECT==1]
    - golden/gamescope cases.json parses to 66 cases [HEAD=65 EXPECT==66], one carrying `recordedAt` 51329e5d648b308756ec03220b970dbe1edb3361 [HEAD=0 EXPECT==1], and `deltas.json` still holds no entry [HEAD=0 EXPECT==0 @14928d118 GUARD MUTATION: a delta added for a new case, hiding a decode disagreement instead of fixing it, makes it 1]
    - The RED commit precedes the GREEN commit, and the SUMMARY quotes the RED output and both rig-proof outputs
    - `git show --name-only --format= HEAD~1 HEAD` names only paths in this task's `<files>`
  </acceptance_criteria>
  <done>A stored numeric gameWidth builds gamescope's `-w 1920` from the V8-recorded golden through the crate, the prepare step answers the recorded TS result for 65 cases instead of rejecting, and the recording is reproducible from the saved patch.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Record every other non-string form from the pre-port TS and widen the prepare replay to all twelve gamescope fields</name>
  <files>src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/cases.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/MANIFEST.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected/cmd-non-string-text-fields/, src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected/cmd-non-boolean-switches/, src-tauri/crates/gamelib-launch/tests/golden_builders.rs, src-tauri/crates/gamelib-launch/tests/golden_launch.rs, src-tauri/crates/gamelib-launch/src/builders/gamescope.rs, .planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch</files>
  <read_first>
    - .planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch (Task 1's scratch edit, to extend)
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs (only the Task 1 helper and test, found with grep for a_non_string_gamescope_setting_answers_the_recorded_text_case)
  </read_first>
  <behavior>
    - golden/gamescope `cmd-non-string-text-fields` (V8-recorded, new-CLI help, four builds) replays:
      (1) {enableLimiter: true, fpsLimiter: 60, fpsLimiterNoFocus: 15}.
      (2) Every one of the twelve fields null, with enableUpscaling and enableLimiter true.
      (3) {enableUpscaling: true, gameWidth: 0, gameHeight: 1.5, upscaleWidth: 1e21, upscaleHeight: 1e-7, upscaleMethod: 1, windowType: 2}.
      (4) {enableUpscaling: true, enableLimiter: true, gameWidth: true, gameHeight: false, upscaleWidth: [1920, 1080], upscaleHeight: [], fpsLimiter: {}, fpsLimiterNoFocus: false, upscaleMethod: ['fsr'], windowType: {type: 'fullscreen'}}.
    - golden/gamescope `cmd-non-boolean-switches` (V8-recorded, new-CLI help, four builds) replays:
      (1) {enableUpscaling: 1, gameWidth: '1280'}.
      (2) {enableUpscaling: 0, gameWidth: '1280', enableLimiter: null, fpsLimiter: '60', enableForceGrabCursor: 0}.
      (3) {enableUpscaling: null, enableLimiter: 'yes', fpsLimiter: '60', enableForceGrabCursor: 1}.
      (4) {enableUpscaling: 'yes', windowType: 'fullscreen', enableLimiter: [], fpsLimiter: '30', enableForceGrabCursor: {}}.
    - The prepare replay re-runs all 135 eligible Linux cases with every change applied: each of the six value fields' decimal text becomes its number, every "" among the twelve fields becomes null, and the switches go true to 1 and false to 0. Every case answers its recorded result.json (upscaling 65, limiter 70).
    - One eligible case with additionalOptions set to the number 1 answers Err containing `additional options`. The TS threw from shlex there too, so the outcome matches.
  </behavior>
  <action>
    1. Record the two cases. If $WT from Task 1 is gone, recreate it exactly as Task 1 steps 1-2 did (hooks skipped, `pnpm install --frozen-lockfile`, then `git -C "$WT" apply` the saved patch). Append the two cases from `<behavior>` to `nonStringCases()`, after `cmd-numeric-game-width`, in the order given. Each gets `recordedAt` set to the full sha, help `NEW_HELP`, and every settings object cast `as unknown as Partial<Settings>`. Set `GAMESCOPE_FLOOR` to 68. Run write mode, then compare mode, with Task 1's commands; both must exit 0. Overwrite the patch with the new cumulative `git -C "$WT" diff -- src/backend/__tests__/oracle/launchGamescope.oracle.test.ts`.

    2. Run the same rig proof. $WT's `cases.json` minus its last two entries must deep-equal the repo's 66-case `cases.json`, and `diff -rq` of the two `expected` folders must print exactly two `Only in` lines for $WT, naming the two new ids. On anything else, stop, copy nothing, and report. Never type an expected value.

    3. Port and replay. Copy `cases.json`, `MANIFEST.json` (count 68, floor 68) and the two new expected folders. Do not copy `deltas.json`. Set `GAMESCOPE_FLOOR` to 68 and update both comments in golden_builders.rs. The replay should be green on Task 1's decoder with no code change. If a build differs, the decoder disagrees with V8 on that form. That is within this todo's scope, so fix the decoder in gamescope.rs (never an expected file), add a unit test for the form, and record it in the SUMMARY as a deviation. If the difference is outside the gamescope decode, stop and report it.

    4. Widen the prepare test in golden_launch.rs. Apply every edit in `<behavior>` to all 135 eligible cases, and assert n == 135, u == 65, l == 70. The print format stays the same, so it reads `replayed 135 (upscaling 65, limiter 70)`. Add the one `additionalOptions` arm: take the first eligible case, set `additionalOptions` to the number 1, and require that the helper answers `Err` containing `additional options`. Update the test's doc comment to name all three decoders it exercises.

    5. Commit as `test(quick-261128-thg): ...` by explicit path, with the Task 1 hygiene rules. Add gamescope.rs only if step 3 changed it.
  </action>
  <verify>
    <automated>O=$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_builders --test golden_launch -- --nocapture 2>&1) && printf '%s\n' "$O" | grep -q 'golden gamescope: compared 68 floor 68$' && printf '%s\n' "$O" | grep -qF 'golden prepare_launch non-string gamescope: replayed 135 (upscaling 65, limiter 70)' && printf '%s\n' "$O" | grep -qF 'golden prepare_launch: compared 582 (linux 379) of 582 floor 582' && cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib builders::gamescope && cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib --test golden_builders --test golden_launch -- -D warnings && rustfmt --edition 2021 --check src-tauri/crates/gamelib-launch/src/builders/gamescope.rs src-tauri/crates/gamelib-launch/tests/golden_builders.rs src-tauri/crates/gamelib-launch/tests/golden_launch.rs && node -e 'const fs=require("fs");const B="src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/";const c=JSON.parse(fs.readFileSync(B+"cases.json","utf8")),m=JSON.parse(fs.readFileSync(B+"MANIFEST.json","utf8")),d=JSON.parse(fs.readFileSync(B+"deltas.json","utf8"));const S="51329e5d648b308756ec03220b970dbe1edb3361";const ids=["cmd-numeric-game-width","cmd-non-string-text-fields","cmd-non-boolean-switches"];const bad=[];if(c.length!==68)bad.push("cases "+c.length);if(m.count!==68||m.floor!==68)bad.push("manifest");const tail=c.slice(65);if(JSON.stringify(tail.map(x=>x.id))!==JSON.stringify(ids))bad.push("ids");if(tail.some(x=>x.recordedAt!==S)||c.filter(x=>x.recordedAt).length!==3)bad.push("recordedAt");if(d.length!==0)bad.push("deltas");for(const id of ids)for(const f of ["result.json","spawns.json"])if(!fs.existsSync(B+"expected/"+id+"/"+f))bad.push("missing "+id+"/"+f);if(bad.length){console.error("gamescope goldens: "+bad.join(", "));process.exit(1)}' && grep -q 'cmd-non-string-text-fields' .planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch && grep -q 'cmd-non-boolean-switches' .planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch # no prettier check: .rs has no prettier parser (rustfmt checks it); fixtures, the patch and .planning are prettier-ignored</automated>
  </verify>
  <acceptance_criteria>
    - golden/gamescope cases.json holds 68 cases [HEAD=65 EXPECT==68]; the last three ids are, in order, `cmd-numeric-game-width`, `cmd-non-string-text-fields` and `cmd-non-boolean-switches`, each with `recordedAt` the 40-hex sha [HEAD=0 EXPECT==3]; MANIFEST count [HEAD=65 EXPECT==68] and floor [HEAD=65 EXPECT==68]; `deltas.json` entries [HEAD=0 EXPECT==0 @14928d118 GUARD MUTATION: a V8/Rust mismatch documented as a delta instead of fixed in the decoder makes it 1]
    - `const GAMESCOPE_FLOOR: usize = 68;` in golden_builders.rs [HEAD=0 EXPECT==1]
    - The 65 earlier expected folders are byte-identical: Task 2's `diff -rq` printed only the two `Only in` lines, and the SUMMARY quotes it
    - The prepare replay line reads `replayed 135 (upscaling 65, limiter 70)` [HEAD: no such test, EXPECT: present]
  </acceptance_criteria>
  <done>Every non-string form the TS accepted in a gamescope group is pinned by a V8-recorded golden and answers the recorded TS result end to end through prepare_launch, and the only remaining failure, a non-text additionalOptions, fails in both.</done>
</task>

<task type="auto">
  <name>Task 3: Close out: remove the scratch rig, run the regression set and move the todo to completed</name>
  <files>.planning/todos/pending/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md, .planning/todos/completed/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md</files>
  <read_first>
    - .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md (only its `## Resolution (...)` section, for the house shape)
  </read_first>
  <action>
    1. Remove the scratch worktree with `git worktree remove --force "$WT"` only. Do not run `git worktree prune`: the other prunable entries in `git worktree list` belong to other sessions.

    2. Run the regression set with `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib --test golden_builders --test golden_launch --test stub_gamescope -- --nocapture`, in the background if it runs past 180 s. Its golden lines must read: builders 124, gamescope 68, prepare_launch 582 (linux 379), prepare_wine 391, and the non-string replay 135. Then run `cargo check --manifest-path src-tauri/Cargo.toml -p gamelib-launch-cli` (the crate's consumer) and the field-name grep in the verify. After that, run `graphify update .` (CLAUDE.md asks for it after code changes; graphify-out is untracked, so there is nothing to stage).

    3. Close the todo. Append a `## Resolution (2026-11-28, quick 261128-thg)` section, shaped like the completed runner-window todo's, saying:
       - what changed: the per-field decoders and their JS rules, `js_number` reuse, and the new additional-options message;
       - the three recorded cases, their `recordedAt` and the patch path;
       - the RED output in one line each;
       - the prepare replay: 135 cases, upscaling 65 and limiter 70;
       - the one remaining failure: a non-text additionalOptions, which the TS threw on too (shlex `split(1920)`: `this.string.charAt is not a function`);
       - that the oracle records each argv element as its `String()` text, with the measured Node spawn behaviour.
       Keep the frontmatter as it is, then run `git mv` from `.planning/todos/pending/` to `.planning/todos/completed/`. Stage the completed path with an explicit `git add --` after the edit, and commit as `docs(quick-261128-thg): ...` under the Task 1 hygiene rules. Only the two todo paths may be staged. Leave `.planning/STATE.md` and the SUMMARY to the quick workflow.

    4. The SUMMARY must quote: the hygiene baseline, both rig proofs, the RED output, the `node -p` outputs used by the float unit test, the regression golden lines, and the confirmation that `git config core.hooksPath` still prints `.husky`.
  </action>
  <verify>
    <!-- planner-discipline-allow: 51329e5d -->
    <automated>W=$(git worktree list) && ! printf '%s\n' "$W" | grep -q 51329e5d && test -f .planning/todos/completed/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md && test ! -e .planning/todos/pending/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md && grep -q '^## Resolution (2026-11-28, quick 261128-thg)$' .planning/todos/completed/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md && O=$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib --test golden_builders --test golden_launch --test stub_gamescope -- --nocapture 2>&1) && printf '%s\n' "$O" | grep -q 'golden builders: compared 124 floor 124$' && printf '%s\n' "$O" | grep -q 'golden gamescope: compared 68 floor 68$' && printf '%s\n' "$O" | grep -qF 'golden prepare_launch: compared 582 (linux 379) of 582 floor 582' && printf '%s\n' "$O" | grep -qF 'golden prepare_launch non-string gamescope: replayed 135 (upscaling 65, limiter 70)' && printf '%s\n' "$O" | grep -q 'golden prepare_wine: compared 391 ' && cargo check --manifest-path src-tauri/Cargo.toml -p gamelib-launch-cli && test "$(grep -rln --include='*.rs' -E '\.(game_width|game_height|upscale_width|upscale_height|fps_limiter|fps_limiter_no_focus|window_type|upscale_method|enable_upscaling|enable_limiter|enable_force_grab_cursor)\b' src-tauri)" = "src-tauri/crates/gamelib-launch/src/builders/gamescope.rs" && test "$(git config core.hooksPath)" = ".husky" && H=$(git log --grep='(quick-261128-thg)' --format=%H) && test -n "$H" && N=$(git show --name-only --format= $H) && F=$(printf '%s\n' "$N" | sed '/^$/d' | sort -u | grep -v -E '^(src-tauri/crates/gamelib-launch/(src/builders/gamescope\.rs|src/runner/sanitize\.rs|src/prepare/launch\.rs|tests/golden_builders\.rs|tests/golden_launch\.rs|tests/fixtures/golden/gamescope/.*)|\.planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/.*|\.planning/todos/(pending|completed)/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare\.md)$'); test -z "$F" # no prettier check: the two todo paths are under .planning, prettier-ignored (--file-info: ignored true)</automated>
  </verify>
  <acceptance_criteria>
    - `git worktree list` entries at the recording commit [HEAD=0 EXPECT==0 @14928d118 GUARD MUTATION: Task 1 step 1 raises it to 1, and skipping this task's step 1 leaves it at 1]
    - The pending todo path is gone and the completed one exists with the Resolution heading [HEAD: pending exists, completed absent]
    - Files outside gamescope.rs that name a GamescopeSettings field [HEAD=0 EXPECT==0 @14928d118 GUARD MUTATION: a consumer elsewhere reading game_width as the String type this plan changes to Option makes it 1]; the grep lists gamescope.rs alone
    - Every commit whose subject carries `(quick-261128-thg)` touches only this plan's paths: the unrelated dirty files were never staged
  </acceptance_criteria>
  <done>The scratch rig is gone, the regression lines are unchanged apart from gamescope 68 and the new 135 replay, and the todo is closed in completed/ with its resolution.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| GamesConfig/<app>.json -> prepare_launch | A user-editable (hand-edited) settings file whose gamescope group is decoded into a spawned child's argv |
| scratch worktree -> repo fixtures | Expected values recorded outside the repo are copied in |
| pnpm registry -> scratch worktree | `pnpm install` in the worktree fetches the locked set of the recording commit |
| this task's commits -> the shared working tree | Other quick tasks' uncommitted edits sit in the same tree and crate |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261128-thg-01 | Denial of service | `GamescopeSettings` decode in prepare/launch.rs | medium | mitigate | Per-field lenient decoders: no value in a switch, value, method or window-type field can fail the decode, so one malformed field costs at most its flag (Tasks 1-2). Proven by the 135-case prepare replay and the V8-recorded goldens |
| T-261128-thg-02 | Tampering | gamescope argv built from hand-edited values | low | accept | The decoded text goes in as one argv element after its own flag, never through a shell, exactly as the TS's array did. A value that is not text is no more dangerous than the string the UI already writes there. The `additionalOptions` split, the one field parsed into several arguments, stays strict |
| T-261128-thg-03 | Repudiation | golden expected values of the three new cases | medium | mitigate | Only oracle-written files are copied, each time after the recreated rig reproduces every earlier case byte for byte (deep-equal cases.json, `diff -rq` showing only the new ids). Each case carries `recordedAt`, and the cumulative oracle edit is saved as 261128-thg-oracle-recording.patch (Tasks 1-2) |
| T-261128-thg-04 | Information disclosure | the oracle run in the scratch worktree | low | mitigate | The oracle runs every case on a fresh fake HOME inside `withPinnedBaseEnv` (two-profile rule, isolated arm); the builder reads no profile, so no real-profile arm exists to justify |
| T-261128-thg-05 | Tampering | other in-flight quick tasks' uncommitted files | medium | mitigate | Explicit-path staging only, a `git diff --cached --name-only` check before every commit, no restore/stash/revert of unlisted paths, cargo targets scoped so their test files are not compiled, and Task 3's gate over every `(quick-261128-thg)` commit's file list |
| T-261128-thg-SC | Tampering | npm/pip/cargo installs | high | mitigate | No new package: the worktree runs `pnpm install --frozen-lockfile` over the lockfile committed at 51329e5d6, under the session scratchpad, with git hooks skipped on `worktree add`, and it is removed in Task 3. No cargo dependency is added (`js_truthy` and `js_number` already exist in the tree) |
</threat_model>

<verification>
- golden/gamescope replays 68 cases at floor 68; golden/builders 124, golden/prepare_launch 582 (linux 379) and golden/prepare_wine 391 are unchanged.
- `a_non_string_gamescope_setting_answers_the_recorded_text_case` replays 135 prepare cases with non-string gamescope values against their recorded TS results, and refuses a non-text additionalOptions.
- The gamescope.rs unit tests cover each decoder's forms, including the float fraction and exponent texts taken from `node -p`.
- clippy `-D warnings` and rustfmt `--check` are clean over the five touched Rust files.
- No prettier check is due: every non-Rust path written is prettier-ignored, and `.rs` has no prettier parser (planning-time `--file-info`).
</verification>

<success_criteria>
- The todo's defect is gone: a number or null in a gamescope field no longer rejects launch_prepare, and each field behaves as the pre-port TS did, by V8-recorded evidence.
- The numeric `gameWidth` golden vector and its siblings were recorded at 51329e5d648b308756ec03220b970dbe1edb3361 and never typed.
- The scratch worktree is removed, the todo is in completed/, and only this plan's paths were committed.
</success_criteria>

<output>
Create `.planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-SUMMARY.md` when done
</output>
