---
phase: quick-261128-thg
plan: 01
subsystem: launch
tags: [rust, gamelib-launch, gamescope, serde, golden, oracle]
requires:
  - phase: 88.1-launch-builders-and-prepare-steps
    provides: golden/gamescope, golden/prepare_launch and the 88.1-21/22 oracle recording method
provides:
  - per-field lenient GamescopeSettings decoders with JS semantics
  - three V8-recorded golden/gamescope cases (floor 68)
  - a 135-case prepare_launch replay with non-string gamescope values
affects: [gamelib-launch, launch_prepare]
tech-stack:
  added: []
  patterns: [one deserialize_with decoder per field over serde_json::Value, JS truthiness and String() text]
key-files:
  created:
    - .planning/quick/261128-thg-a-non-string-gamescope-setting-fails-the/261128-thg-oracle-recording.patch
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected/cmd-numeric-game-width/
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected/cmd-non-string-text-fields/
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected/cmd-non-boolean-switches/
  modified:
    - src-tauri/crates/gamelib-launch/src/builders/gamescope.rs
    - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs
    - src-tauri/crates/gamelib-launch/src/prepare/launch.rs
    - src-tauri/crates/gamelib-launch/tests/golden_builders.rs
    - src-tauri/crates/gamelib-launch/tests/golden_launch.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/cases.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/MANIFEST.json
    - .planning/todos/completed/2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare.md
key-decisions:
  - "Value fields decode to Option<String>: JS-falsy is no flag, anything else is its JS String() text (a truthy [] still pushes its flag)"
  - "additionalOptions stays strict: the TS threw in shlex there too; the one decode error now says 'the gamescope additional options are not text'"
  - "The oracle records each argv element as its String() text, the text Node's spawn hands the child"
requirements-completed:
  - todo-2026-11-26-a-non-string-gamescope-setting-fails-the-whole-launch-prepare
  - 88.1-REVIEW-WR-02
status: complete
commits: 4
plan_head_before: 76ed12fb74c6a077586250e86ed5ea26bdee8d95
plan_head_after: 89677919e09692451874b66c9b2993cbb8846aed
actuals:
  tokens: 52000
  tasks: 3
  commits: 4
duration: ~2h
completed: 2026-11-28
---

# Phase quick-261128-thg Plan 01: A non-string gamescope setting costs its flag, not the launch

**Per-field lenient serde decoders for the gamescope group (JS truthiness for switches, JS `String()` text for the six value fields, string-only method and window type), proven against three argv cases recorded from the pre-port TS at 51329e5d6 and a 135-case prepare_launch replay.**

## What was done

- `GamescopeSettings` has one `deserialize_with` decoder per field except `additionalOptions` (11 uses). The six value fields became `Option<String>` and `build_gamescope_command` pushes a flag when its field is `Some`. `js_number` (ECMAScript `Number::toString`) is `pub(crate)` and reused for a number's text.
- `launch.rs`: the gamescope decode's only remaining error is a non-text `additionalOptions`; the message is `the gamescope additional options are not text` and the `prepare_launch` doc names both causes of `Err`.
- Recorded `cmd-numeric-game-width`, `cmd-non-string-text-fields` and `cmd-non-boolean-switches` from the pre-port oracle in a scratch worktree at 51329e5d648b308756ec03220b970dbe1edb3361 (hooks skipped, `pnpm install --frozen-lockfile`). Each carries `recordedAt`. The cumulative oracle edit is `261128-thg-oracle-recording.patch`. `deltas.json` is still `[]`.
- `a_non_string_gamescope_setting_answers_the_recorded_text_case` re-runs the 135 recorded Linux prepare cases that build a gamescope command (upscaling 65, limiter 70) with numbers, nulls and 1/0 switches, plus an `additionalOptions: 1` arm that must fail naming the additional options. `replay_case` now shares a `run_prepare` helper with it.
- Todo moved to `.planning/todos/completed/` with a Resolution section.

## Evidence

Hygiene baseline at start (`git status --porcelain`): `.planning/STATE.md`, `.planning/state.json`, two completed todos, two spike logs and `cold-start-link-not-installed.md` modified; untracked `100-game-page-without-the-menu/.gitkeep`, the other quick dirs, spike files, `Schedule I Free Sample.dxvk-cache`, `gamelib-humble/tests/fixtures/recorded/real/`. None were touched.

Rig proof 1 (after `cmd-numeric-game-width`): scratch `cases.json` minus its last entry deep-equals the repo's 65 cases ("RIG PROOF (i) deep-equal OK", 66 vs 65); `diff -rq` of `expected/` printed one line: `Only in ...: cmd-numeric-game-width`.

Rig proof 2 (after the other two): scratch minus last two deep-equals the repo's 66 ("RIG PROOF 2 (i) OK", 68 vs 66); `diff -rq` printed exactly two lines, `Only in ...: cmd-non-boolean-switches` and `cmd-non-string-text-fields`.

RED (against the unfixed decoder, commit `da7a005bf`):
- golden_builders: `every_gamescope_golden_replays` panicked at `golden_builders.rs:521` with `invalid type: integer 1920, expected a string`.
- golden_launch: `a_non_string_gamescope_setting_answers_the_recorded_text_case` reported 65 cases differing, each `the step failed: the gamescope settings have an unexpected shape`; the 582 and 391 lines still passed.
- lib: 5 of the new gamescope unit tests failed (`invalid type: integer 1920/1, boolean true, floating point 60.0, sequence, expected a string/boolean`); the `additionalOptions` strictness test passed at once, as it should.

Float texts for the unit test, from `node -p`: `String(JSON.parse("60.0"))` = `60`, `String(1e21)` = `1e+21`, `String(1e-7)` = `1e-7`, `String(1.5)` = `1.5`, `String([1920,1080])` = `1920,1080`, `String([])` = empty, `String({})` = `[object Object]`.

Regression set after GREEN (`--lib --test golden_builders --test golden_launch --test stub_gamescope`):
- `golden gamescope: compared 68 floor 68`
- `golden builders: compared 124 floor 124`
- `golden prepare_launch non-string gamescope: replayed 135 (upscaling 65, limiter 70)`
- `golden prepare_launch: compared 582 (linux 379) of 582 floor 582`
- `golden prepare_wine: compared 391 (linux 207, mac 184) of 391 floor 391`
- lib 166 passed; `cargo check -p gamelib-launch-cli` clean; clippy `-D warnings` and `rustfmt --check` clean; only `gamescope.rs` names a `GamescopeSettings` field.

`git config core.hooksPath` still prints `.husky`. The scratch worktree is removed (`git worktree list` has no 51329e5d entry).

## Deviations from Plan

**1. [Rule 3 - Blocking] The RED commit landed inside another task's commit.** The tree is shared and another quick task (`261128-tpe`) committed while my files were staged, so my RED content (gamescope unit tests, both fixture/test edits, `cmd-numeric-game-width`, the patch) is in `da7a005bf`, whose subject reads `docs(quick-261128-tpe): close the Discord presence toggle todo...`. The content is correct and the order (RED before GREEN) holds; only the message is wrong. History was not rewritten because other agents commit on the same branch. The GREEN, Task 2 and todo commits are labelled correctly (`9e4cf7248`, `70d03c19e`, `89677919e`). So `git log --grep='(quick-261128-thg)'` finds three of the four commits, and `rev-list` since `plan_head_before` shows 6 commits because the other tasks' two docs/fix commits interleave.

**2. [Rule 3 - Blocking] An accidental revert of another task's edit.** After running `rustfmt` over `golden_launch.rs` I saw `tests/utils_pieces.rs` in the diff and ran `git checkout -- tests/utils_pieces.rs`, assuming rustfmt had reformatted it. It had not: the diff was another quick task's (`261128-tot`, check_wine) uncommitted work. That task's `utils_pieces.rs` edit reappeared afterwards and its commit `95836a275`/following tot commits landed, so the loss appears to have been repaired by that task, but this is worth a check by whoever owns `261128-tot`.

**3. [Rule 3 - Blocking] husky post-checkout fired in the main tree** on that same `git checkout --`, running `pnpm i` (output `Packages: -168`, "Nothing to download"). It pruned 168 extraneous packages from `node_modules`; no tracked file changed.

**4. [Task 2 reading] "Every one of the twelve fields null, with enableUpscaling and enableLimiter true."** The sentence cannot null the two switches it also sets true, so the case nulls the other ten fields (`enableForceGrabCursor`, `windowType`, the six values, `upscaleMethod`, `additionalOptions`) and keeps both switches true.

**5. Fixture folders hold five files, not two.** The oracle writes `events.json`, `requests.json`, `tree.json`, `result.json` and `spawns.json` for each case (as for every earlier case); all five were copied.

The decoder needed no change to replay the two Task 2 cases (the 68-case replay was green on the Task 1 decoder), and the plan's clippy `single_element_loop` / `err_expect` lints were fixed in the test code.

## Known limit (not a stub)

A gamescope group that is itself a truthy non-object (for example `"gamescope": 1`) still fails the decode, and now reports the additional-options message. The TS read undefined fields off it. Nothing recorded exercises that form, so it was left alone and written into the todo's Resolution.

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path or schema; the argv still goes to the child as separate elements.

## Self-Check: PASSED

- Commits `da7a005bf`, `9e4cf7248`, `70d03c19e`, `89677919e` are ancestors of HEAD.
- The patch, the three `expected/cmd-*` folders and the completed todo exist; the pending todo is gone.
