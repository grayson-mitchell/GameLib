---
phase: quick-261220-gsm
plan: 01
type: execute
wave: 1
depends_on: ["261220-gsl"]
files_modified:
  - src-tauri/crates/gamelib-gog/src/game/setup_retry.rs
  - src-tauri/crates/gamelib-gog/src/game/mod.rs
  - src-tauri/crates/gamelib-gog/src/game/move_install.rs
  - src-tauri/crates/gamelib-gog/src/game/update.rs
  - src-tauri/crates/gamelib-gog/tests/golden_install.rs
  - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json
autonomous: true

must_haves:
  truths:
    - "If the setup after a GOG move fails with an error a retry can cure (step, read, elevation), the game comes back out of the bottle's `installed_games`. The next Play then runs the setup again, under the launch hook's one-retry bound."
    - "The same holds for the setup after a GOG update"
    - "A setup that returns after shutdown began also takes the mark back, whatever it answered. This matches the launch hook (`prefix_updated_hook`)."
    - "A setup that fails with an error no retry can cure (language, manifest, redist-arguments, empty-command) keeps the mark. A retry would fail the same way, and the launch hook keeps it too."
    - "A setup that succeeds keeps the mark, and the `installed_games` file is left byte-identical"
    - "Move and update still answer `{ status: 'done' }` and still write their existing warning line unchanged. Any new log line names no path."
  artifacts:
    - path: src-tauri/crates/gamelib-gog/src/game/setup_retry.rs
      provides: "`owes_rerun` (pure decision), `mark_folders` (pure folder list) and `settle_setup_mark` (the effect over `installed_games::remove`), with unit tests"
    - path: src-tauri/crates/gamelib-gog/tests/golden_install.rs
      provides: "move and update setup-failure tests that seed `<prefix>/installed_games` and assert whether the mark was taken back or kept"
  key_links:
    - from: src-tauri/crates/gamelib-gog/src/game/move_install.rs
      to: src-tauri/crates/gamelib-gog/src/game/setup_retry.rs
      via: "move_claimed calls settle_setup_mark with run_setup's result and the stored settings it already read"
    - from: src-tauri/crates/gamelib-gog/src/game/update.rs
      to: src-tauri/crates/gamelib-gog/src/game/setup_retry.rs
      via: "the Windows-build branch of the update calls settle_setup_mark with setup's result and game_settings"
    - from: src-tauri/crates/gamelib-gog/src/game/setup_retry.rs
      to: src-tauri/crates/gamelib-launch/src/prepare/installed_games.rs
      via: "installed_games::remove(folder, app): the same file prepare_wine_begin marks and the launch hook's PendingMark takes back"
---

<objective>
When the GOG setup that runs after a move or an update fails in a way a later run could get past, it must run again. Todo:
`.planning/todos/pending/2026-12-20-gog-setup-failure-after-move-or-update-never-retried.md` (92.2 code review WR-30).

The problem is confirmed at HEAD:
- `move_install.rs:247-258` and `update.rs:459-468` only log a warning when `setup` fails.
- The game stays listed in the bottle's `installed_games`. `prepare_wine_begin` then answers `prefix_updated: false` on the next Play, so the launch hook `prefix_updated_hook` never runs the setup again.
- After a move, the registry entries still name the old folder. After an update, a new setup step is skipped.

The fix follows the todo's Solution:
- For an error where `SetupError::retry_can_cure` is true, take the game back out of `installed_games`. The next Play then runs the setup again, under the launch hook's one-retry bound.
- Do not touch `ctx.failed_setups()`. The next Play's failure is that bound's first failure.
- Also take the mark back when the setup returned after shutdown began, the same rule the launch hook applies.
- An error no retry can cure keeps the mark. That skip is permanent, as it already is in the launch hook. See `## Decision for user`.

Output: a new `game/setup_retry.rs` with pure helpers and the effect, wired into move and update. Golden tests over the seeded `installed_games` file. Both `*-setup-failure-is-a-warning` delta entries are amended.

Phase 98 (`.claude/worktrees/phase-98`) changes only `gamelib-gog/src/launch/hooks.rs` in this crate. None of these files overlap with it, so there is no merge risk. Do not touch `src/launch/steps.rs` or `src/setup.rs`. Sibling 261220-gsl owns `setup.rs` and also writes `golden/install/deltas.json`, which is why this plan depends on it.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-12-20-gog-setup-failure-after-move-or-update-never-retried.md
@src-tauri/crates/gamelib-gog/src/game/move_install.rs
@src-tauri/crates/gamelib-gog/src/game/update.rs

Interfaces to use. Read only the ranges named; do not read the whole files.
- `gamelib_launch::prepare::installed_games::{remove, FILE_NAME}` (`src-tauri/crates/gamelib-launch/src/prepare/installed_games.rs:51`): `remove(folder: &Path, app_name: &str) -> io::Result<bool>`. It returns `Ok(false)` when there is no file or the game is not listed, and `InvalidData` for a file that is not a JSON array. It rewrites only `<folder>/installed_games`.
- `SetupError` (`src-tauri/crates/gamelib-gog/src/setup.rs:100-150`). It is `Copy` and has `category()` and `retry_can_cure()`. Do NOT edit `setup.rs` (sibling 261220-gsl owns it).
- How the launch picks the folder it marks (`gamelib-launch/src/prepare/wine_begin.rs:228-256`): the launch settings' `winePrefix`. On macOS with CrossOver, it is the CrossOver bottle folder instead. The engine overlay puts a bottle-backed game in `bottle_dir(<home>, bottle_name)`. That name is the stored `wineCrossoverBottle` (legacy or per-game) or the per-game name (`gamelib-engine/src/launch/step.rs:580-602`, `game_prefix.rs`, `tool_settings.rs:205-290`).
- Path helpers, all pure:
  - `gamelib_engine::bottles::paths::{bottle_dir(home: &Path, name: &str) -> String, is_clean_bottle_name(&str) -> bool}`. `bottle_dir` does not sanitise, so callers must gate the name with `is_clean_bottle_name` first.
  - `gamelib_engine::game_engine::per_game_bottle_name(runner: &str, app_name: &str) -> Option<String>`, already sanitised.
  - The user home is `ctx.launch.engine.paths.user_home`.
- The launch hook's rules to mirror: `src-tauri/crates/gamelib-gog/src/launch/steps.rs:388-470` (`prefix_updated_hook`, `take_the_mark_back`). Its failure warning reads `Could not take {app_name} back out of the bottle after its setup failed`.
- Test rig: `src-tauri/crates/gamelib-gog/tests/golden_install.rs:2577-2722`. This covers `windows_build_with_setup`, `bottled_ports`, whose stored settings are `{ "winePrefix": <prefix> }`, `setup_failure_lines` and the two existing tests. The world for `move--darwin--openrsync` and `update--darwin--capture-title` has `Platform::Mac`.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: End-to-end for move: a curable setup failure after a move takes the game out of installed_games</name>
  <files>src-tauri/crates/gamelib-gog/src/game/setup_retry.rs, src-tauri/crates/gamelib-gog/src/game/mod.rs, src-tauri/crates/gamelib-gog/src/game/move_install.rs, src-tauri/crates/gamelib-gog/tests/golden_install.rs</files>
  <behavior>
    - `owes_rerun(None, false)` is false.
    - `owes_rerun(Some(SetupError::Step | Read | Elevation(_)), false)` is true.
    - `owes_rerun(Some(Language | Manifest | Redist | EmptyCommand), false)` is false.
    - `owes_rerun(_, true)` is true for every input, including `None`.
    - `mark_folders(Platform::Windows, ..)` is empty, because a Windows host writes no mark.
    - On Linux it is only the non-empty stored `winePrefix`.
    - On macOS it is, in order and deduplicated:
      - the non-empty stored `winePrefix`;
      - `bottle_dir(home, wineCrossoverBottle)` when the stored name passes `is_clean_bottle_name`;
      - `bottle_dir(home, per_game_bottle_name("gog", app))`.
    - A stored bottle name such as `../x` is skipped, and an empty or missing `winePrefix` is skipped.
    - Golden: `a_move_whose_setup_fails_still_answers_done_and_warns` seeds `<prefix>/installed_games` with `["<app>","other"]` before each move. After the failing run (winepath `""`, category `step`) the file is `["other"]`. After the working run it is byte-identical to the seed. The existing status, record and warning assertions stay as they are.
  </behavior>
  <action>
1. Create `src/game/setup_retry.rs` with a `//!` header. The header says this module settles the `installed_games` mark after the setup that a move or an update runs (WR-30). It is the move/update counterpart of `prefix_updated_hook`'s mark rules.
2. Register the module as `pub mod setup_retry;` in `src/game/mod.rs`, next to the other `pub mod` lines.
3. In it, define three items:
   - `pub fn owes_rerun(error: Option<SetupError>, shutting_down: bool) -> bool`: `shutting_down || error.is_some_and(SetupError::retry_can_cure)`.
   - `pub fn mark_folders(platform: Platform, user_home: &Path, app: &str, settings: &Value) -> Vec<PathBuf>`: implement it exactly as the behavior block describes. It is pure: it never touches the filesystem and never runs CrossOver. The launch's CrossOver probe would report the same default-location folder, so a probe adds nothing worth a spawn here. A bottle outside CrossOver's default Bottles folder is not covered; note that in a doc comment.
   - `pub fn settle_setup_mark(ctx: &GogCtx, app: &str, settings: &Value, error: Option<SetupError>)`:
     - Return at once unless `owes_rerun(error, ctx.shutdown().token().is_cancelled())`.
     - Otherwise call `gamelib_launch::prepare::installed_games::remove(folder, app)` on every folder from `mark_folders(ctx.platform, &ctx.launch.engine.paths.user_home, app, settings)`.
     - If any `remove` returns `Err`, write ONE warning through `super::install::log(ctx, Level::Warning, ..)` reading `Could not take {app} back out of the bottle after its setup failed`. Use the same text as `take_the_mark_back` in `launch/steps.rs`; do not edit that file. Name no path and no OS error text (Prohibition 1).
     - Do not read or write `ctx.failed_setups()`. The next Play's failure must be the launch hook's first failure, so it fails the launch once and is then bounded.
     - Taking the mark out of an extra candidate folder costs at most one extra setup run on the next Play. That is the intended direction of error; say so in a doc comment.
4. Wire it into `move_claimed` in `src/game/move_install.rs`:
   - Bind `run_setup(ctx, app, ports).await` to a result.
   - Keep the existing warning on `Err` byte-identical.
   - Then call `settle_setup_mark(ctx, app, &settings, result.err())`. `settings` is the `ports.steps.game_settings(app)` value the function already reads at line 200.
   - The answer stays `Ok(Status::done())`.
5. Add the unit tests from the behavior block as a `#[cfg(test)] mod tests` in `setup_retry.rs`. Build the `Elevation(_)` case from whatever `ElevationError` variant is constructible.
6. Extend the move golden test as the behavior block says. Write the seed with `std::fs::write(prefix.path().join(gamelib_launch::prepare::installed_games::FILE_NAME), ..)` and compare the file's text after the move. The test's `world.app` is the app id to seed. Update the test's doc comment to name the new expectation and WR-30.
7. Write the tests first and watch the golden assertion fail at HEAD, then implement.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-gog --lib game::setup_retry 2>&1 | grep -E '^test .*FAILED|panicked|^error|test result' | tail -40</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-gog --test golden_install a_move_whose_setup 2>&1 | grep -E '^test .*FAILED|panicked|^error|test result' | tail -40</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-gog && grep -v '^\s*//' src/game/move_install.rs | grep -c 'settle_setup_mark'</automated> [HEAD=0 EXPECT>=1]
    <automated>cd /Users/graysonmitchell/Projects/GameLib && cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-gog --check</automated> [HEAD=exit 0 EXPECT=exit 0]
    Formatter note (CLAUDE.md verify-block formatter rule): `npx prettier --file-info` reports `.rs` files as `"ignored": false, "inferredParser": null`. Prettier has no parser for them, so `--check` would match nothing. It is omitted here, and `cargo fmt --check` is the formatter gate.
  </verify>
  <done>
    - Both cargo commands print `test result: ok` and no FAILED, panicked or error line.
    - A move whose setup fails with `step` leaves `installed_games` without the app and keeps the other entries.
    - A move whose setup succeeds leaves the file byte-identical.
    - The move still answers done and writes the same single warning.
    - `cargo fmt --check` exits 0.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Expand to update, pin that an incurable error keeps the mark, and amend the two deltas</name>
  <files>src-tauri/crates/gamelib-gog/src/game/update.rs, src-tauri/crates/gamelib-gog/tests/golden_install.rs, src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json</files>
  <behavior>
    - `an_update_whose_setup_fails_still_answers_done_and_warns` seeds `<prefix>/installed_games` with `["<app>","other"]`. After the update (winepath `""`, category `step`) the file is `["other"]`. The existing status-frame, push and warning assertions are unchanged.
    - New test `a_move_whose_setup_cannot_finish_keeps_the_mark`:
      - Arrange: a move over the same `move--darwin--openrsync` world with a working winepath, but with an install record the setup cannot get past. Set `golden["installed"]["before"][0]["language"]` to a non-language value such as `"1"`, so the setup answers `SetupError::Language`.
      - Assert: the status is done; the one warning reads `Failed to run setup instructions on move for {title} Error: language`; the seeded `installed_games` file is byte-identical afterwards.
      - Fallback: if the rig cannot produce `language` (for example, the move rewrites the record's language first), use any other category whose `retry_can_cure()` is false that the rig can reach. Name it in the SUMMARY. The assertion that the mark is kept is required either way.
  </behavior>
  <action>
1. In `src/game/update.rs`, in the `record_platform == "windows" && (windows_host || prefix_exists)` branch:
   - Bind the `setup(..)` result.
   - Keep the existing `Failed to run setup instructions on update: {category}` warning byte-identical.
   - Then call `super::setup_retry::settle_setup_mark(ctx, app, &game_settings, result.as_ref().err().copied())`.
   - The order of `send_game_status(.., "done")`, the `pushGameToLibrary` emit and `Ok(Status::done())` is unchanged. The Linux `run_post_install` branch is untouched.
2. Extend the update golden test and add the incurable-keep move test as the behavior block says. Reuse the seeding pattern from Task 1, and factor it into a small helper fn beside `setup_failure_lines` if it is used three times.
3. In `tests/fixtures/golden/install/deltas.json`, append one sentence to the end of each of the existing values `gog-move-setup-failure-is-a-warning` and `gog-update-setup-failure-is-a-warning`. Do not rename either key or change its case list; `golden_install.rs:98` and `:1250` list them with `&[]`. The sentence says:
   - Since quick 261220-gsm (WR-30), a failure a retry can cure (`SetupError::retry_can_cure`), or a setup that returned after shutdown began, also takes the game back out of the bottle's `installed_games`. This covers the stored prefix and, on macOS, the stored and per-game CrossOver bottle folders.
   - The next Play therefore runs the setup again under the launch hook's one-retry bound.
   - An error no retry can cure keeps the mark, as the launch hook does.
   - The sentence names the tests that pin this.
4. Edit the JSON by hand. The file is prettier-ignored, so match the existing one-line-per-key layout and escaping.
5. Sibling 261220-gsl lands first and adds its own key to this file. Keep its entry intact, and touch only the two values named in step 3.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-gog --test golden_install 2>&1 | grep -E '^test .*FAILED|panicked|^error|test result' | tail -40</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-gog --lib 2>&1 | grep -E '^test .*FAILED|panicked|^error|test result' | tail -40</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-gog && grep -v '^\s*//' src/game/update.rs | grep -c 'settle_setup_mark'</automated> [HEAD=0 EXPECT>=1]
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-gog && python3 -I -c "import json,sys; d=json.load(open('tests/fixtures/golden/install/deltas.json')); print(sum('261220-gsm' in d[k] for k in ('gog-move-setup-failure-is-a-warning','gog-update-setup-failure-is-a-warning')))"</automated> [HEAD=0 EXPECT=2]
    <automated>cd /Users/graysonmitchell/Projects/GameLib && cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-gog --check</automated> [HEAD=exit 0 EXPECT=exit 0]
    Formatter note: `deltas.json` reports `"ignored": true` under `npx prettier --file-info`, and the `.rs` files have no prettier parser. A prettier check would prove nothing and is omitted; `cargo fmt --check` covers the Rust, and the `json.load` above checks the JSON.
  </verify>
  <done>
    - The whole `golden_install` target and the crate's lib tests pass with no FAILED, panicked or error line.
    - An update whose setup fails with `step` takes the game out of `installed_games`. A move whose setup fails with an incurable category keeps it.
    - Both delta values are amended, and the JSON still parses.
    - `cargo fmt --check` exits 0.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| stored game settings -> filesystem | `winePrefix` and `wineCrossoverBottle` come from the user's game config and become folders whose `installed_games` file is rewritten |
| general log | lines written to `gamelib.log` must name no path (Prohibition 1) |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-gsm-01 | Tampering | setup_retry::mark_folders | low | mitigate | The stored bottle name is gated by `is_clean_bottle_name` before `bottle_dir`, and the per-game name comes from `per_game_bottle_name`, which is already sanitised. `installed_games::remove` writes only the fixed `installed_games` file name, with a serialised array, and never deletes a folder. |
| T-gsm-02 | Information disclosure | setup_retry::settle_setup_mark log line | low | mitigate | One fixed warning naming the app id only. No folder, no OS error text. |
| T-gsm-03 | Denial of service | over-removal of a mark | low | accept | Taking the mark out of an extra candidate folder costs one extra setup run on the next Play. That is the outcome this fix wants after a failed setup. |
</threat_model>

<verification>
- Every `<automated>` command above passes, with filtered output only (CLAUDE.md token economy).
- `git diff --stat` touches only the six `files_modified` paths.
- Stage those paths by name. Never use `git add -A`, and never stage `92.3-HUMAN-UAT.md`, `.planning/debug/*`, `.planning/quick-batches/*` or the `.dmg`.
</verification>

<success_criteria>
- After a move or update, a GOG setup that fails curably no longer leaves the game marked in the bottle, so the next Play reruns the setup (WR-30).
- An incurable failure and a successful setup keep the mark, and move and update still answer done.
- Both behaviours are pinned by golden tests over the real `installed_games` file, and the D-13 delta record says so.
</success_criteria>

## Decision for user

When the skip is permanent, no notice is added for the user. This covers an incurable category (language, manifest, redist-arguments, empty-command) on any host, and a curable one on a Windows host, where no `installed_games` mark exists and launch runs no setup. A Windows elevation refusal already raises the `setupElevation` notice. In the other cases the log warning stays the only signal, which matches what the launch hook does today. The todo's other option, notifying the user, needs new user-facing wording, so this plan keeps the conservative option. Say if you want a notice, and with what text.

<output>
Create `.planning/quick/261220-gsm-gog-setup-that-fails-after-a-move-or-update-is-never-run-aga/261220-gsm-SUMMARY.md` when done
</output>
