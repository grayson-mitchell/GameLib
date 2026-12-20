---
phase: quick-261220-gsl
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-gog/src/setup.rs
  - src-tauri/crates/gamelib-gog/tests/golden_setup.rs
  - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json
  - src-tauri/crates/gamelib-gog/src/launch/steps.rs
autonomous: true

must_haves:
  truths:
    - "On macOS and Linux, a GOG setup Wine step that did not run (refused) is a failed step: `setup` answers `SetupError::Step`, logs no `Setup: Finished`, and runs no later step"
    - "A setup Wine step that started but did not finish (no exit code: could not spawn, timed out, cancelled, or ended by a signal) is a failed step the same way"
    - "A setup Wine step that exited with a non-zero code logs one fixed warning naming only the code, and the setup goes on (see Decision for user)"
    - "No new log line carries a path, the command text, stdout or stderr"
    - "`golden/install/deltas.json` names the change under its own key with a reason, and every recorded `setup--` case still replays unchanged"
  artifacts:
    - path: src-tauri/crates/gamelib-gog/src/setup.rs
      provides: "pub fn wine_step_answer(ctx, &WineCommandResult) -> Result<(), StepFailed>, called by GamelibSetupSteps::run_wine_command"
    - path: src-tauri/crates/gamelib-gog/tests/golden_setup.rs
      provides: "ScriptedSteps that can answer through wine_step_answer, and the end-to-end tests through setup()"
    - path: src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json
      provides: "key gog-setup-wine-step-not-run-is-a-failed-step"
  key_links:
    - from: src-tauri/crates/gamelib-gog/src/setup.rs
      to: src-tauri/crates/gamelib-wine/src/wine_cmd/command.rs
      via: "GamelibSetupSteps::run_wine_command reads the WineCommandResult (ran, code, cancelled, timed_out) that run_wine_command answers, through wine_step_answer"
    - from: src-tauri/crates/gamelib-gog/src/setup.rs
      to: src-tauri/crates/gamelib-gog/src/launch/steps.rs
      via: "StepFailed -> SetupError::Step (run_setup_command) -> prefix_updated_hook's retry_can_cure policy (first Play fails with Error: step, the next launches without it)"
---

<objective>
Make a failing Wine step count as a failed GOG setup on macOS and Linux (todo
`.planning/todos/pending/2026-12-13-gog-setup-wine-step-failure-counts-as-finished.md`, IN-03 of `92-REVIEW.md`, deferred
by 92-35).

The problem still exists at HEAD `fae27421a3` (checked 2026-12-20). `GamelibSetupSteps::run_wine_command`
(`src-tauri/crates/gamelib-gog/src/setup.rs` 380-400) awaits `gamelib_wine::wine_cmd::command::run_wine_command` and throws
the `WineCommandResult` away, then answers `Ok(())`. So a refused Wine command (invalid Wine, failed prefix check), one
that could not be spawned, one cut short by a timeout or a quit, and one that exited non-zero all count as run: the walk
goes on, logs `Setup: Finished` (setup.rs 1389), and the launch hook keeps the bottle's `installed_games` mark.

What the result means (from the code, not guessed):
- `WineCommandResult.ran` is false only for a refusal before spawn (`not_run`, command.rs 100-105).
- `run_prepared` (command.rs 339-385) sets `ran: true` and copies `code`, `timed_out` and `cancelled` from `SpecOutput`.
  `SpecOutput.code` (gamelib-core process.rs 172-176) is `None` when the program could not be spawned, was timed out or
  cancelled, or a signal ended it.
- `wait: false` (what setup passes) only skips `wineserver --wait`. The command itself is still awaited to its exit,
  so `code` is the installer's own exit code.
- Windows is a different path: steps go to `elevation.rs`, where `Start-Process -Wait` without `-PassThru` never reads
  an installer's exit code. Only a launch that failed (a declined UAC prompt, a spawn that did not start) counts there.

Purpose: a setup step that did not run is no longer reported as a finished setup. The existing `SetupError::Step`
policy then takes over. The launch hook (`prefix_updated_hook`, steps.rs 408+) takes the mark back and fails the first
Play with `Error: step`; the next Play launches without the setup. Move and update log the warning
(`gog-move-setup-failure-is-a-warning`, `gog-update-setup-failure-is-a-warning`). Nothing in that policy changes here.

Output: `wine_step_answer` in setup.rs wired into the production seam, end-to-end tests through `setup()` in
golden_setup.rs, the delta key in `golden/install/deltas.json`, and one corrected doc sentence in steps.rs.

Phase 98's worktree (`.claude/worktrees/phase-98`) has not changed any of the four files (checked against its merge
base `cd96e12963`; it touches only `gog/src/launch/hooks.rs` and `wine/src/wine_cmd/mod.rs`), so there is no merge risk.
Sibling 261220-gsm (move/update setup retry) may also touch `launch/steps.rs`. This plan changes only a doc
sentence there, and `files_modified` declares it so the batch can sequence the two. Neither item needs the other first.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-12-13-gog-setup-wine-step-failure-counts-as-finished.md

Read only these ranges (the files are large):
- src-tauri/crates/gamelib-gog/src/setup.rs 95-170 (SetupError, retry_can_cure, SetupOutcome), 211-260 (StepFailed,
  WineCommand, the SetupSteps trait), 279-401 (GamelibSetupSteps), 1060-1092 (run_setup_command), 1380-1392 (the
  `Setup: Finished` line). The `log(ctx, Level, &str)` helper used throughout the file is the one to call.
- src-tauri/crates/gamelib-wine/src/wine_cmd/command.rs 74-105 (WineCommandResult, not_run), 338-385 (run_prepared)
- src-tauri/crates/gamelib-core/src/process.rs 170-188 (SpecOutput: when `code` is None)
- src-tauri/crates/gamelib-gog/tests/golden_setup.rs 1-80 (header, imports, SETUP_FLOOR), 487-640 (ScriptedSteps and
  its SetupSteps impl), 770-790 (the replay's ScriptedSteps literal), 1364-1378 (the existing deltas.json key test),
  1506-1595 (spawn_with, linux_steps, log_lines), 1862-1910 (setup_on_linux_checks_wine_first_and_runs_through_wine,
  the model for the new tests: Linux fixture, seed_setup, windows_install, three runWineCommand calls)
- src-tauri/crates/gamelib-gog/src/launch/steps.rs 390-408 (prefix_updated_hook's doc)
- src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json (the shape and tone of a reason: what the TS
  did, what Rust does, `D-13 fix as you go`, which recorded cases differ, which test holds it)
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A setup Wine step that did not run or did not finish fails the setup, end to end through setup()</name>
  <files>src-tauri/crates/gamelib-gog/src/setup.rs, src-tauri/crates/gamelib-gog/tests/golden_setup.rs</files>
  <behavior>
    All in golden_setup.rs, on the Linux fixture of setup_on_linux_checks_wine_first_and_runs_through_wine (seed_setup,
    windows_install, request, spawn_with with no codes). That setup issues three runWineCommand calls when every step
    succeeds.
    - Scripted results [not run (ran false)]: setup answers Err(SetupError::Step). Exactly one runWineCommand is
      recorded (the walk stopped). log_lines has the warning `Setup: a Wine step did not run` under the Gog prefix, in
      the level/prefix format log_lines renders. No line is `Setup: Finished`.
    - Scripted results [ran true, code None, cancelled true]: Err(SetupError::Step), one runWineCommand, the warning
      `Setup: a Wine step did not finish`, no `Setup: Finished`.
    - Scripted results [code Some(0), code Some(3010), code Some(0)] (all ran): Ok with failed_elevated_steps 0, three
      runWineCommand, exactly one warning `Setup: a Wine step exited with code 3010`, and `Setup: Finished` is logged.
    - Direct calls of wine_step_answer on the fixture's ctx: Some(0) answers Ok and adds no log line. ran true with
      timed_out true and code None answers Err(StepFailed). No line it writes contains the scripted stdout or stderr
      text: script both as a sentinel such as `SENTINEL-OUT`/`SENTINEL-ERR` plus a `/tmp/x` path, and assert none of
      the log lines contains either.
    The ScriptedSteps queue is empty in the replay and in linux_steps' default. That keeps today's Ok(()), so every
    recorded `setup--` case and SETUP_FLOOR (18) are unchanged.
  </behavior>
  <action>
    RED first: write the tests above in golden_setup.rs and run them. They must fail, because wine_step_answer does not
    exist yet. Then GREEN:

    In setup.rs, add a public function `wine_step_answer(ctx: &GogCtx, result: &WineCommandResult) -> Result<(), StepFailed>`
    next to GamelibSetupSteps. Import WineCommandResult from `gamelib_wine::wine_cmd::command` alongside the existing
    run_wine_command import. No Cargo.toml change: gamelib-wine is already a dependency. Rules, checked in this order:
    (1) `ran` false: log at Level::Warning the fixed text `Setup: a Wine step did not run` and answer Err(StepFailed).
    (2) `cancelled` or `timed_out` true, or `code` None: log `Setup: a Wine step did not finish` and answer
    Err(StepFailed). A None code means it could not be spawned, was timed out or cancelled, or a signal ended it, per
    SpecOutput's doc. (3) `code` Some(0): Ok(()) with no line. (4) Any other Some(code): log
    `Setup: a Wine step exited with code {code}` and answer Ok(()). This last rule is the conservative choice recorded
    under Decision for user below. It matches the Windows host, where the elevated path never reads an installer's exit
    code. Never put stdout, stderr, the command parts or any path into a line. Write a doc comment on the function that
    says this, cites the delta key `gog-setup-wine-step-not-run-is-a-failed-step` and IN-03 of 92-REVIEW, and explains
    why a non-zero exit is a warning: redistributable installers exit non-zero on success (3010 reboot required, 1641,
    1638 a newer version present), and failing them would fail the first Play under the launch hook's retry policy.

    In GamelibSetupSteps::run_wine_command, keep the result of the run_wine_command call and answer
    `wine_step_answer(&self.ctx, &result)` in place of the unconditional Ok(()). Replace the one-line comment above the
    call, which records the old TS behaviour of ignoring the result, with one line pointing at wine_step_answer. The
    `Self::view(...)?` early StepFailed stays as it is. Do not change the SetupSteps trait signature, run_setup_command,
    SetupError or retry_can_cure: a StepFailed already becomes SetupError::Step there, and retry_can_cure already says
    Step is curable.

    In golden_setup.rs, give ScriptedSteps two new fields: `ctx: GogCtx` (the fixture's, cloned) and
    `wine_results: Mutex<VecDeque<WineCommandResult>>`. VecDeque is already imported; add the WineCommandResult import
    from `gamelib_wine::wine_cmd::command`. In its run_wine_command, record the call exactly as today, then pop the next
    scripted result. When there is one, answer `wine_step_answer(&self.ctx, &result)`, so the test drives the same
    function production uses. When the queue is empty, answer Ok(()) as today. Set both fields in the two struct
    literals: the replay's (around line 775), with an empty queue, and linux_steps. Write the new tests next to
    setup_on_linux_checks_wine_first_and_runs_through_wine, with `#[tokio::test(start_paused = true)]` like their
    neighbours. Do not touch any golden fixture JSON.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test -p gamelib-gog --test golden_setup 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-gog && sed -n '/^impl SetupSteps for GamelibSetupSteps/,/^}/p' src/setup.rs | grep -c "dropped the result" [HEAD=1 EXPECT==0]; sed -n '/^impl SetupSteps for GamelibSetupSteps/,/^}/p' src/setup.rs | grep -c "wine_step_answer" [HEAD=0 EXPECT>=1]</automated>
    Prettier: every path this task writes is a `.rs` file, which prettier has no parser for (`npx prettier --file-info`
    gives `inferredParser: null`), so there is no prettier check. rustfmt stands in: `cargo fmt -p gamelib-gog -- --check`
    run from src-tauri.
  </verify>
  <done>
    golden_setup passes, including the new tests and the unchanged replay of all 18 owned cases. Production
    run_wine_command answers through wine_step_answer. A refused or unfinished step makes `setup` answer
    SetupError::Step with no `Setup: Finished` line. A non-zero exit logs the code and the setup goes on. The RED run
    failed before the GREEN change.
  </done>
</task>

<task type="auto">
  <name>Task 2: Record the delta and correct the launch hook's doc</name>
  <files>src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json, src-tauri/crates/gamelib-gog/tests/golden_setup.rs, src-tauri/crates/gamelib-gog/src/launch/steps.rs</files>
  <action>
    deltas.json: add the key `gog-setup-wine-step-not-run-is-a-failed-step` as the last member. Keep the file valid JSON
    with one member per line, as today. Its reason, in the voice of the other entries, says five things. (a) The TS
    `runGogSetup` ignored `runWineCommand`'s result, so on macOS and Linux a refused Wine command, one that could not
    start, and one cut short counted as run: the setup logged `Setup: Finished`, the launch hook kept the bottle's
    `installed_games` mark, and nothing ran the setup again. (b) Rust reads the result: not run, or no exit code (could
    not spawn, timed out, cancelled, ended by a signal), is a failed step. Setup then answers `step`, with
    `Setup: a Wine step did not run` or `Setup: a Wine step did not finish`. (c) A non-zero exit logs
    `Setup: a Wine step exited with code <n>` and the setup goes on, as on Windows, where the elevated path never reads
    an installer's code and redistributables exit non-zero on success. (d) `D-13 fix as you go`, IN-03 of 92-REVIEW.
    (e) No recorded case differs: the oracle's Wine calls are answered by the scripted seam. Name the new golden_setup
    tests that hold it.

    golden_setup.rs: in the module header's **Deltas** paragraph, add the new key with one clause on what it means. Add
    a `#[test]` next to golden_setup_deltas_json_names_the_redist_abort_delta. It asserts that `golden/install/deltas.json`
    holds `gog-setup-wine-step-not-run-is-a-failed-step` as a string longer than 80 characters, the same check the
    other delta tests make.

    steps.rs: prefix_updated_hook's doc (lines 405-407) says GOG's production Wine command ignores its result, so a step
    the quit cut short can answer Ok. Rewrite that sentence: a Wine step or a prefix check the quit cut short answers
    `Step` (link `crate::setup::wine_step_answer`). Keep the rest of the bullet, and the hook's behaviour, exactly as
    they are. This is the only change to steps.rs.
  </action>
  <verify>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-gog && python3 -c "import json;d=json.load(open('tests/fixtures/golden/install/deltas.json'));k='gog-setup-wine-step-not-run-is-a-failed-step';assert k in d and len(d[k])>80, k;print(len(d))" [HEAD=24, key absent EXPECT==25, key present]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri/crates/gamelib-gog && grep -B20 "^pub async fn prefix_updated_hook" src/launch/steps.rs | grep -c "drops the command's result" [HEAD=1 EXPECT==0]; grep -B20 "^pub async fn prefix_updated_hook" src/launch/steps.rs | grep -c "wine_step_answer" [HEAD=0 EXPECT>=1]</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo test -p gamelib-gog 2>&1 | grep -E "^test result|FAILED|panicked|^error" | tail -40</automated>
    <automated>cd /Users/graysonmitchell/Projects/GameLib/src-tauri && cargo fmt -p gamelib-gog -- --check 2>&1 | tail -20 && CARGO_TARGET_DIR=/Users/graysonmitchell/Projects/GameLib-gate-target cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings 2>&1 | tail -5</automated>
    Prettier: `deltas.json` is prettier-ignored (`npx prettier --file-info` gives `"ignored": true`), and the two `.rs`
    files have no prettier parser. Every path this task writes is outside prettier, so the check is omitted.
  </verify>
  <done>
    deltas.json holds the new key with its reason (25 members). The new key test passes. The steps.rs sentence no
    longer says a cut-short step answers Ok. The whole gamelib-gog test suite, rustfmt and clippy (-D warnings) are
    green. One commit, staging only the four files in files_modified by explicit path (never `git add -A`; leave
    92.3-HUMAN-UAT.md, `.planning/debug/*`, `.planning/quick-batches/*` and the .dmg alone).
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Wine child process -> gamelib.log | an installer's stdout/stderr and the setup's command line (user folders, install paths) could reach the log |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261220gsl-01 | I | setup.rs wine_step_answer log lines | low | mitigate | three fixed texts. The only variable is the integer exit code. Task 1's sentinel test asserts no stdout/stderr text or path reaches a line |
| T-261220gsl-02 | D | first Play after a failed Wine step | low | accept | a Step error fails the first launch once, then launches without setup (existing retry_can_cure policy). A non-zero exit does not fail the step, so redist success codes cannot block a launch |
| T-261220gsl-SC | Tampering | npm/pip/cargo installs | low | accept | no package is added |
</threat_model>

<verification>
- `cargo test -p gamelib-gog` green with the gate target. golden_setup still compares exactly SETUP_FLOOR (18) cases.
- The grep gates above move from their HEAD baselines to the expected values.
- Live check (out of band, not a task here): the first real Mac `gog_setup` run whose Wine step is refused should log
  `Setup: a Wine step did not run` and `GOG setup failed: step`, not `Setup: Finished`.
</verification>

<success_criteria>
A refused or unfinished setup Wine step on macOS/Linux makes the GOG setup answer `step`. It is no longer a finished
setup. A non-zero exit is a logged warning that names only the code. The change is recorded as a named delta, and
every recorded golden case still replays.
</success_criteria>

## Decision for user

Should a setup Wine step that exits with a non-zero code fail the setup, or only log a warning?

The todo offers both: fail the step on `ran == false` or a non-zero code, "or at least" log a warning with the code.
This plan takes the conservative split:
- A step that did not run, or did not finish (no exit code), fails the setup.
- A non-zero exit is one warning with the code, and the setup goes on.

Reasons:
- Windows never reads an installer's exit code: `Start-Process -Wait` has no `-PassThru`.
- Redistributable installers exit non-zero on success: 3010, 1641, 1638.
- A `step` error fails the first Play under the launch hook. Making every non-zero exit a failure could block many first
  launches, and it would stop the remaining redists.

To make non-zero exits fail too: change rule (4) of `wine_step_answer` to answer `Err(StepFailed)`, and update the
delta's reason. Optionally, keep an allowlist of known success codes.

<output>
Create `.planning/quick/261220-gsl-a-failing-wine-setup-step-counts-as-a-finished-gog-setup-tod/261220-gsl-SUMMARY.md` when done
</output>
