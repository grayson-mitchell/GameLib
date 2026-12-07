---
phase: quick-261204-qmr
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-launch/tests/batch_refusal.rs
  - .planning/todos/pending/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md
  - .planning/todos/completed/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md
files_deleted:
  - .planning/todos/pending/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md
autonomous: true
requirements: ["quick:261204-qmr"]

estimate:
  # T1 tracer 25k (one pub fn + one Run method + the call site in call_runner.rs, a logged-run helper and one
  # test in batch_refusal.rs, a cold gamelib-launch test compile) + T2 20k (the caller's-writer line, two
  # extended tests, windows_quoting + clippy runs) + T3 10k (todo move + Resolution, planning-gates).
  # estimate-calibration 2026-12-04: factor 1, 0 samples, confidence low.
  tokens: 55000
  raw_tokens: 55000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "On a Windows context with powershell.exe not on PATH (the direct path), a runner call whose bin ends in .bat or .cmd (any case) still fails with error and stderr exactly `spawn EINVAL`, abort None, and never reaches the spawn seam, for helper and game runs alike (D-01)"
    - "That refusal writes one ERROR line to the general log (gamelib.log) that names the batch file by its file name only and says batch-file launch targets (.bat, .cmd) are not supported on the direct launch path, immediately before the existing `Error running command \"...\": spawn EINVAL` line"
    - "When the caller hands log writers (a game's launch log, the log the user opens from the game page), the same explanation is written to each of them as one ERROR line"
    - "Off Windows, and on the PowerShell form (powershell.exe on PATH), no explanation is written and the batch file is spawned exactly as before"
    - "tests/windows_quoting.rs is unchanged and still asserts that BATCH_REFUSAL equals the text Node throws"
    - "The todo sits in .planning/todos/completed/ with a `## Resolution (quick 261204-qmr, 2026-12-04)` section recording D-01 and that item 2 (embedded-quote command-line bytes) needs no code change"
  artifacts:
    - path: "src-tauri/crates/gamelib-launch/src/runner/call_runner.rs"
      provides: "pub fn batch_refusal_explanation(program) and Run::refuse_batch_file, called from the direct-path batch check"
      contains: "pub fn batch_refusal_explanation"
    - path: "src-tauri/crates/gamelib-launch/tests/batch_refusal.rs"
      provides: "tests asserting the explanation in the general log and the caller's writers, and its absence off Windows and on the PowerShell form"
      contains: "batch_refusal_explanation"
    - path: ".planning/todos/completed/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (quick 261204-qmr, 2026-12-04)"
  key_links:
    - from: "call_runner() direct-path check `if windows && !use_powershell && is_batch_file(&run.program)`"
      to: "Run::refuse_batch_file"
      via: "return run.refuse_batch_file()"
      pattern: "run\\.refuse_batch_file\\(\\)"
    - from: "Run::refuse_batch_file"
      to: "ctx.log_sink.general + the caller's LogTargets, then classify_failure(BATCH_REFUSAL, false)"
      via: "the explanation is logged first, then the unchanged classified failure is returned"
      pattern: "classify_failure\\(BATCH_REFUSAL, false\\)"
---

<objective>
Close the todo `.planning/todos/pending/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md`
by keeping batch-file launch targets refused on the Windows direct path and making the refusal explain itself.

**D-01 (user decision, 2026-12-04, locked — do not revisit):** `.bat`/`.cmd` launch targets stay REFUSED on the
Windows direct (non-PowerShell) path in `call_runner`, matching Node, because cmd.exe argument quoting is an
injection surface (T-88.2-20). No cmd.exe /c support is added, and the refusal is not rerouted to the PowerShell
form. The classified failure text stays `BATCH_REFUSAL` (`spawn EINVAL`) exactly, because
`tests/windows_quoting.rs` asserts it equals Node's text.

Purpose: today a refused batch file leaves only `Error running command "echo.bat ...": spawn EINVAL` in
gamelib.log and nothing after `Game Output:` in the game's launch log. A user cannot tell from either that the
launch target being a batch file is the reason.

Output: an explanation line in the general log and in the caller's writers on the refusal path only, tests for
it in `tests/batch_refusal.rs`, and the todo moved to `completed/` with a dated Resolution.

**How the refusal reaches the user (investigated while planning; the executor need not repeat it):**
`Run::classify_failure` (call_runner.rs, about line 561) does three things on a non-abort failure.
(1) `error_handler(message)` unless `skipErrorHandler`: `error_handler.rs::error_handler` opens a modal only
for "appears to be deleted", a `legendary ... .py` traceback, or "No saved credentials", so `spawn EINVAL` shows
the user nothing. (2) One `Level::Error` general-log line, `Error running command "<general_command>": <message>`.
(3) It returns `ExecResult { error: Some(message), stderr: message, .. }` to the caller (the RPC entry at
`src/lib.rs` about line 292). The caller's writers (the game's launch log) received the `Running command:` header
and, for a named app, `Game Output:` before the check, and nothing after. The surfaces that change no existing
assertion are therefore the two logs. `batch_refusal.rs` never reads its `RecordingLogSink`, `windows_quoting.rs`
asserts only `result.error`, and no golden carries a `.bat`/`.cmd` runner bin (the `after.bat` in
`readopt.rs`/`stub_game.rs` is an after-launch script, not a `call_runner` bin). Putting text into the result
would break D-01 and the `windows_quoting.rs` pin, so the result is untouched.

**When the direct path is taken:** `use_powershell` is `windows && powershell_on_path(&host.path)`, cached per
`ctx.runner` (about line 902). On Windows the direct path, and so this refusal, is reached only when
powershell.exe is not on PATH. The explanation says so, because it is the one fact a user needs to diagnose it.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md
@src-tauri/crates/gamelib-launch/tests/batch_refusal.rs

<interfaces>
From src-tauri/crates/gamelib-launch/src/runner/call_runner.rs (read lines 440-450, 531-593, 939-1030 only; the file is 1677 lines):
- `pub const BATCH_REFUSAL: &str = "spawn EINVAL";` (line 444) and `pub fn is_batch_file(program: &str) -> bool` (line 447).
- `file_name_of` is already imported from `super::redact` (line 36): the last non-empty segment on `/` or `\`.
- `Entry`, `Level`, `Prefix` from gamelib_log are already in scope; `lock(..)` comes from `super`.
- `struct Run` fields used here: `ctx: LaunchCtx` (`ctx.log_sink: Arc<dyn LaunchLogSink>`), `program: String`
  (the runner bin as given), `log_prefix: Prefix`, `targets: Arc<Mutex<LogTargets>>`.
- `fn classify_failure(&self, message: &str, intended: bool) -> ExecResult` (line 561): keep it unchanged.
- The header write to the caller's writers (lines 947-973) is the pattern to copy for one line: take
  `ctx.log_sink.stamp()` for `(ts, tz)`, build `Entry::Line { ts, tz, level, prefix: Prefix::General, msg }`, call
  `targets.batches(|_| vec![entry])`, hand the result to `ctx.log_sink.submit(..)`, all only when
  `!targets.is_empty()`.
- The check (lines 1023-1030): `if windows && !use_powershell && is_batch_file(&run.program) { return run.classify_failure(BATCH_REFUSAL, false); }`

From src-tauri/crates/gamelib-launch/src/runner/stream.rs:
- `trait LaunchLogSink { fn stamp(&self) -> (u64, i32); fn submit(&self, batches: Vec<TargetBatch>); fn general(&self, prefix: Prefix, level: Level, msg: &str); }`.
  `general`'s doc: the message is one line, and a CR or LF in it is escaped.
- `LogHandOff` JSON (`logTargets` items): `{ "target": {...}, "rotate": bool, "disabled"?: bool }`; `disabled` and
  `rotate` default to false.

From src-tauri/crates/gamelib-launch/tests/common/mod.rs:
- `pub struct RecordingLogSink { pub frames: Mutex<Vec<Value>>, pub general: Mutex<Vec<(Level, Prefix, String)>> }`,
  `Default`. A line frame is `{ "target": {"kind": "game", "appName", "runner", "type"}, "rotate": bool, "line": { "level": "ERROR", "prefix", "message" } }`.
- `Level::as_str()` gives `"DEBUG" | "INFO" | "WARNING" | "ERROR"`. The test file imports `gamelib_log::Level`
  directly, because `common` only `use`s it and does not re-export it.
- A game log target the decoder accepts (from `golden_wine_launch.rs` line 1671):
  `{"target": {"kind": "game", "appName": "sideload-app", "runner": "sideload", "type": "launch"}, "rotate": true}`.
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Tracer — a refused batch file explains itself in gamelib.log (one path, end to end)</name>
  <files>src-tauri/crates/gamelib-launch/src/runner/call_runner.rs, src-tauri/crates/gamelib-launch/tests/batch_refusal.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-launch/tests/batch_refusal.rs (whole file, 90 lines)
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs lines 440-450, 531-593, 939-1030 (do not read the whole file)
  </read_first>
  <behavior>
    - Test `a_refused_batch_file_is_explained_in_the_general_log`: for bins `echo.bat`, `ECHO.BAT`, `Setup.Cmd`
      and the deep path `D:\Users\alice\Tools\Setup.Cmd`, a Windows run (empty PATH, so the direct path) still answers
      `error == Some("spawn EINVAL")`, `stderr == "spawn EINVAL"`, `abort == None`, spawns == 0 (D-01 unchanged). The
      sink's `general` holds exactly one entry whose message equals `batch_refusal_explanation(bin)`, at
      `Level::Error`. That message contains the bin's file name in double quotes, plus the phrases
      `batch-file launch targets` and `not supported on the direct launch path`. For the deep path it contains
      `"Setup.Cmd"` and does not contain `alice` or `Tools`. The general entry right after it starts with
      `Error running command` and ends with `: spawn EINVAL`.
    - The existing tests keep passing unchanged (they keep calling `run(..)` with the same signature).
  </behavior>
  <action>
    Implements D-01: the refusal stays, its result text stays `BATCH_REFUSAL`, and only an explanation is added.

    Step 0, before any edit: record the clippy baseline for the crate. Run
    `cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets --message-format=short 2>&1 | grep -c ': warning: '`
    and keep the number in the SUMMARY (Task 2 compares against it).

    RED. In `tests/batch_refusal.rs`, add `run_logged(platform, path, args) -> (ExecResult, usize, Arc<RecordingLogSink>)`:
    the body of today's `run`, except that it keeps the `Arc<RecordingLogSink>` it hands to `with_log_sink` and
    returns it. Make `run` call `run_logged` and drop the sink, so its signature and every existing test stay as
    they are. Import `gamelib_launch::runner::call_runner::batch_refusal_explanation` and `gamelib_log::Level`. Write
    the test in `<behavior>`. Pass the deep-path bin as a Rust string with escaped backslashes. Run it and confirm
    it fails, which here means it does not compile because the function does not exist yet. Commit the RED step
    with `git add` on this test file alone:
    `test(quick-261204-qmr): a refused batch file must explain itself in the general log`.

    GREEN. In `call_runner.rs`, directly under `is_batch_file`:
    - Add `pub fn batch_refusal_explanation(program: &str) -> String`, with a doc comment saying it is the log
      text for a refused batch file and that it names the file by `file_name_of` because the general log never
      carries a directory (a Windows path can hold the user's profile name, the same reduction
      `general_log_command` applies). It returns exactly this one line, with `{name}` = `file_name_of(program)`:
      `Cannot start "{name}": batch-file launch targets (.bat, .cmd) are not supported on the direct launch path, which GameLib takes when powershell.exe is not on PATH, because cmd.exe argument quoting is an injection risk (T-88.2-20). Point the launch target at an executable instead.`
    - In `impl Run`, after `classify_failure`, add `fn refuse_batch_file(&self) -> ExecResult` with a doc comment
      naming the 2026-12-04 decision (quick 261204-qmr). It computes the explanation from `self.program`, writes it
      with `self.ctx.log_sink.general(self.log_prefix, Level::Error, &explanation)`, then returns
      `self.classify_failure(BATCH_REFUSAL, false)` unchanged. The explanation therefore lands immediately before
      classify_failure's `Error running command` line. Task 2 adds the caller's-writer line to this same method.
    - At the check (about line 1028), replace the body with `return run.refuse_batch_file();`. Append one sentence
      to the comment above it: since 2026-12-04 (quick 261204-qmr, a user decision) batch files stay refused here,
      not run through cmd.exe and not rerouted to the PowerShell form; the refusal writes an explanation to the
      logs, and the result keeps Node's text, which `windows_quoting.rs` pins.

    Run the test (green), then `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch`. Commit
    with `git add` on exactly `src-tauri/crates/gamelib-launch/src/runner/call_runner.rs` and
    `src-tauri/crates/gamelib-launch/tests/batch_refusal.rs`:
    `feat(quick-261204-qmr): explain a refused Windows batch-file launch target in gamelib.log`. The working tree
    carries unrelated changes (`src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`, a SteamLogin `.tsx` test,
    untracked `.planning/` dirs). Never stage them, and never use `git add -A`, `git add .` or `git commit -a`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test batch_refusal</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch -- --check</automated>
    Formatter note: `npx prettier --file-info` on both `.rs` paths reports `{ "ignored": false, "inferredParser": null }`
    (measured 2026-12-04). Prettier has no Rust parser, so `prettier --check` cannot check these files and is omitted.
    `cargo fmt --check` (above) is the formatter for them; its baseline was green on 2026-12-04.
  </verify>
  <acceptance_criteria>
    - `grep -c 'pub fn batch_refusal_explanation' src-tauri/crates/gamelib-launch/src/runner/call_runner.rs` is 1
    - `grep -c 'return run.refuse_batch_file();' src-tauri/crates/gamelib-launch/src/runner/call_runner.rs` is 1
    - `grep -c 'pub const BATCH_REFUSAL: &str = "spawn EINVAL";' src-tauri/crates/gamelib-launch/src/runner/call_runner.rs` is 1
    - `cargo test ... --test batch_refusal` passes all tests, including the five pre-existing ones unchanged
  </acceptance_criteria>
  <done>A refused batch file on the Windows direct path still returns `spawn EINVAL` and spawns nothing, and gamelib.log now carries one ERROR line naming the batch file by its file name and saying why, immediately before the existing error line. RED and GREEN commits contain only the two gamelib-launch files.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The explanation reaches the game's launch log, and nowhere a batch file is not refused</name>
  <files>src-tauri/crates/gamelib-launch/src/runner/call_runner.rs, src-tauri/crates/gamelib-launch/tests/batch_refusal.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs lines 939-973 (the header write to the caller's writers), plus the `refuse_batch_file` method added in Task 1
  </read_first>
  <behavior>
    - Test `a_refused_batch_file_is_explained_in_the_callers_log_too`: a Windows `game` run of `run.cmd` whose call
      carries `logTargets` with one game launch target (`appName: "sideload-app"`, `runner: "sideload"`,
      `type: "launch"`, `rotate: true`) still answers `spawn EINVAL` with 0 spawns. The sink's `frames` hold
      exactly one line frame whose `line.message` equals `batch_refusal_explanation("run.cmd")`. That frame has
      `line.level == "ERROR"`, its `target.kind` is `"game"`, and it is the last frame.
    - `only_windows_refuses` (Linux context) additionally asserts that no `general` entry and no frame message
      contains `batch-file launch targets`.
    - `the_powershell_form_runs_a_batch_file_so_it_is_not_refused` additionally asserts the same absence.
    - `an_executable_is_not_refused` additionally asserts the same absence.
  </behavior>
  <action>
    Per D-01, still with no change to the result.

    RED. In `tests/batch_refusal.rs`, add `call_logged(bin, parts, class)`: `call`'s JSON plus the `logTargets`
    array from `<behavior>`. Write the new test, and switch the three existing tests named in `<behavior>` to
    `run_logged` so they can assert the absence. Keep their existing assertions as they are. Add a small helper
    `mentions_batch_explanation(sink) -> bool` that scans `general` messages and every frame's `line.message`
    for `batch-file launch targets`. Run the tests and confirm the new one fails, because no frame carries the
    explanation yet. Commit the RED step with this test file alone:
    `test(quick-261204-qmr): a refused batch file must explain itself in the caller's log`.

    GREEN. In `Run::refuse_batch_file` (call_runner.rs), before the general-log write, write the same explanation
    to the caller's writers when `lock(&self.targets)` is not empty. Copy the header write's shape (lines 947-973):
    `(ts, tz)` from `self.ctx.log_sink.stamp()`, one `Entry::Line { ts, tz, level: Level::Error, prefix: Prefix::General, msg }`
    per writer through `targets.batches(..)`, handed to `self.ctx.log_sink.submit(..)`. Release the targets lock
    before calling `classify_failure`. The writer line uses the same file-name-only text as the general line;
    the header's `safe_command` already names the runner there, so this adds no new source of text. The
    PowerShell branch and the non-Windows branch never reach `refuse_batch_file`, and the new absence assertions
    prove that.

    Leave `tests/windows_quoting.rs` untouched. It asserts only `result.error` against Node's text, which this
    plan does not change. Update the `//!` module doc of `tests/batch_refusal.rs` with one sentence: since quick
    261204-qmr a refusal also writes an explanation, which names the batch file by its file name, to the general
    log and the caller's writers, and this file asserts it.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch`. Commit with `git add` on exactly the
    two gamelib-launch files:
    `feat(quick-261204-qmr): write the batch-file refusal's explanation to the caller's log`.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test batch_refusal</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test windows_quoting</automated>
    <automated>cargo clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets --message-format=short 2>&1 | grep -c ': warning: '</automated>
    The printed count must be no higher than the Task 1 Step 0 baseline, because CI's clippy ratchet fails on any rise.
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch -- --check</automated>
    <automated>git diff --quiet 2993ac756 -- src-tauri/crates/gamelib-launch/tests/windows_quoting.rs</automated>
    `2993ac756` was HEAD when this plan was written. If a commit from outside this task touched `windows_quoting.rs`
    since then, compare against the parent of this task's first commit instead, and say so in the SUMMARY.
    Formatter note: as in Task 1, both written paths are `.rs` with `"inferredParser": null`, so `prettier --check` is
    omitted and `cargo fmt --check` stands in for it.
  </verify>
  <acceptance_criteria>
    - `cargo test ... --test batch_refusal` passes all tests: the five original tests, the Task 1 test and the new caller's-log test
    - `cargo test ... --test windows_quoting` passes. On this Windows host it runs Node's batch row, and
      `batch_files_are_refused_by_node_and_by_the_direct_runner_path_with_one_message` still asserts
      `BATCH_REFUSAL` equals Node's message. If Node is not on PATH the test returns early: say so in the SUMMARY
      rather than claiming the Node comparison ran.
    - The clippy warning count for gamelib-launch is less than or equal to the Step 0 baseline
    - `windows_quoting.rs` has no diff across this task's and Task 1's commits
  </acceptance_criteria>
  <done>The game's launch log and gamelib.log both explain a refused batch file. Neither carries the explanation when the batch file is spawned (off Windows, PowerShell form) or when the bin is an executable. The result text, `windows_quoting.rs` and the clippy count are unchanged.</done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with a dated Resolution (D-01 and item 2) and move it to completed/</name>
  <files>.planning/todos/pending/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md, .planning/todos/completed/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md</files>
  <read_first>
    - .planning/todos/pending/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md (whole file, 37 lines)
    - .planning/todos/completed/2026-11-25-offline-library-shows-no-cover-art.md, from `## Resolution` to the end (the house shape of a Resolution section)
  </read_first>
  <action>
    Convention, measured while planning: there is no `done/` directory. Closed todos live in
    `.planning/todos/completed/` under their original file name. The ten most recently closed ones keep their
    frontmatter byte-for-byte and add no `completed:` key. The closing section is headed
    `## Resolution (quick <id>, <date>)` (commit `2f65fb0c4` is the same kind of close). Follow that convention.

    1. `git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/`, keeping the file name.
       Leave its frontmatter exactly as it is, including `severity: minor`, `platform: windows` and `ready: human`.
    2. Append `## Resolution (quick 261204-qmr, 2026-12-04)` after `## Solution`, hand-wrapped at about 120
       columns like the rest of the file. Prettier ignores `.planning`, so match the surrounding wrap by hand. Write
       it in this order:
       - Open with: "Closed 2026-12-04 by quick 261204-qmr" plus the short hashes of the Task 1 and Task 2 GREEN
         commits (from `git log --oneline -4`).
       - **Decision (item 1, the user's, 2026-12-04, D-01):** batch-file launch targets stay refused on the direct
         path, matching Node. They are not run through cmd.exe and not rerouted to the PowerShell form, because
         cmd.exe's argument rules are not CommandLineToArgvW's and are an injection surface (T-88.2-20). The direct
         path is taken on Windows only when powershell.exe is not on PATH (`use_powershell`, cached per runner
         context), so on a stock install the `Start-Process` form still runs a batch file, unchanged.
       - **What changed:** the result text stays `spawn EINVAL` (`BATCH_REFUSAL`, pinned to Node's text by
         `windows_quoting.rs`). `Run::refuse_batch_file` now writes `batch_refusal_explanation`, which names the
         batch file by its file name only, as one ERROR line to gamelib.log, immediately before
         `Error running command "...": spawn EINVAL`, and to the caller's writers (the game's launch log). Explain
         why those surfaces: `error_handler` opens no modal for `spawn EINVAL`, so the logs are where a user
         actually sees it. The tests are in `tests/batch_refusal.rs`.
       - **Item 2 (embedded quotes): no code change.** libuv's `"a\"b"` and Rust std's `a\"b` differ only in
         command-line bytes. `windows_quoting.rs` asserts on a real exe, for every row, that the CRT parses both to
         the same argument, so no runner argument is mangled. Reopen only if a launch target is found that parses
         its own command line instead of using the CRT.
    3. Run `pnpm -s planning-gates`, then `graphify update .`. Its output is gitignored, so there is nothing to commit.
    4. Commit with `git add` on exactly the completed path. The `git mv` already staged the pending-side delete.
       Confirm with `git status --short` that only the rename is staged:
       `docs(quick-261204-qmr): close the Windows batch-file todo, kept refused and now explained`.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md && test ! -e .planning/todos/pending/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md</automated>
    <automated>f=.planning/todos/completed/2026-11-27-windows-batch-files-and-embedded-quote-command-lines-differ-between-node-and-rust.md; grep -c '^## Resolution (quick 261204-qmr, 2026-12-04)$' "$f" && grep -c '^severity: minor$' "$f" && grep -c '^platform: windows$' "$f" && grep -c '^ready: human$' "$f"</automated>
    Each of the four greps prints 1.
    <automated>pnpm -s planning-gates</automated>
    Formatter note: `npx prettier --file-info` reports both todo paths `{ "ignored": true, "inferredParser": null }`
    (measured 2026-12-04; `.planning` is in `.prettierignore`). `prettier --check` over them would pass while checking
    nothing, so it is omitted. The wrap is matched by hand.
  </verify>
  <done>The todo is in completed/ with unchanged frontmatter and a Resolution that records D-01, what changed and why, and that item 2 needs no code change. planning-gates is green. The commit contains only the rename.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| runner bin → OS process start | The launch target named by a store CLI, a runner, or a sideload game the user added crosses into a process spawn. On Windows a batch file would cross into cmd.exe's own argument parser |
| runner → logs a user shares | gamelib.log and a game's launch log are read in bug reports, so whatever is written there leaves the machine |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261204-qmr-01 | Elevation of Privilege / Tampering | `call_runner` Windows direct path with a `.bat`/`.cmd` bin | high | mitigate | D-01: the refusal at the `is_batch_file` check is kept and returns before any spawn. No cmd.exe /c path is added, and nothing reroutes to the PowerShell form. Tests assert 0 spawns for `.bat`, `.cmd` and mixed case, for helper and game runs (T-88.2-20 stays closed) |
| T-261204-qmr-02 | Information Disclosure | `batch_refusal_explanation` text in gamelib.log and the game launch log | medium | mitigate | The file is named by `file_name_of(program)` only. The Task 1 test asserts that a `D:\Users\alice\Tools\Setup.Cmd` bin yields `"Setup.Cmd"` with neither `alice` nor `Tools` in the line |
| T-261204-qmr-03 | Tampering (log forging) | a bin file name with CR/LF written into the logs | low | accept | `LaunchLogSink::general` escapes CR/LF (trait contract). The writer line carries the same `bin` the existing `Running command:` header already writes to the same writers, so this adds no new source of text |
| T-261204-qmr-SC | Tampering | npm/pip/cargo installs | low | accept | No package is installed or added by this plan, so there is nothing to gate |
</threat_model>

<verification>
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test batch_refusal` green, with the original five tests unchanged in what they assert
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test windows_quoting` green, file untouched
- clippy warning count for gamelib-launch not above the Step 0 baseline; `cargo fmt -- --check` clean
- `pnpm -s planning-gates` green; the todo is in `completed/`
- `git log --stat -5` shows only the two gamelib-launch files and the todo rename across this task's commits.
  `boot_bounds.rs`, the SteamLogin `.tsx` test and the untracked `.planning/` dirs are still unstaged and unmodified by this task
</verification>

<success_criteria>
- Batch-file launch targets stay refused on the Windows direct path with Node's exact `spawn EINVAL` (D-01)
- A user reading gamelib.log or the game's launch log sees which batch file was refused and why
- Item 2 recorded as needing no code change; the todo closed with a dated Resolution citing 261204-qmr
</success_criteria>

<output>
Create `.planning/quick/261204-qmr-keep-windows-batch-file-launch-targets-r/261204-qmr-SUMMARY.md` when done. Record
the clippy baseline and the after count, whether `windows_quoting` ran the Node comparison or returned early,
and the commit hashes.
</output>
