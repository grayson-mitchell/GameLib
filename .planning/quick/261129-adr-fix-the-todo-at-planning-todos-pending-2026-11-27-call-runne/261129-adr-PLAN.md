---
phase: quick-261129-adr
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/runner/stream.rs
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-launch/tests/chunk_oracle/mod.rs
  - src-tauri/crates/gamelib-launch/tests/golden_runner.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
  - src-tauri/crates/gamelib-launch/tests/runner_real.rs
  - .planning/todos/pending/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md
  - .planning/todos/completed/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md
files_deleted:
  - .planning/todos/pending/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md
autonomous: true
requirements: ["quick:261129-adr"]

estimate:
  # T1 tracer 30k (stream.rs + call_runner.rs fix and unit tests, the new chunk oracle, the golden_runner WANT-side
  # rewrite and count pin, a RED run then three cargo runs) + T2 9k (runner_real.rs, CI-only, whole-crate run) + T3 5k
  # (todo move, Resolution, planning-gates). estimate-calibration: factor 1, 0 samples.
  tokens: 44000
  raw_tokens: 44000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A store CLI reply that a pipe splits inside a string, at a space, keeps that space in the ExecResult: the `runner-transcript-nile-json-split` replay answers stdout `{\"games\": [{\"title\": \"Alpha Game\", \"id\": \"a1\"}, {\"title\": \"Beta Quest\", \"id\": \"b2\"}]}`"
    - "stdout read in more than one chunk keeps the line breaks between the chunks (the `runner-transcript-gog-download-interleaved` replay answers `progress 1/30\\nprogress 2/30...`, and a real two-read child answers `o1\\no2`)"
    - "stderr is its chunks joined as they were read: no newline is inserted at a chunk boundary (a real child writing `err ` then `tail` answers `err tail`), and line-ended chunks still answer `e1\\ne2`"
    - "Each of the result's stdout and stderr is trimmed once, at the two ends of the joined text, by the whitespace set JavaScript's trim strips. The window still keeps the last 50 chunks (that rule is 261129-adt's, not this item's)"
    - "The error handler is given the raw window text, stdout then stderr, so its line-scoped Legendary traceback match sees the child's own line ends"
    - "What `onOutput` and the log writers get is unchanged: `stream.json` and `logFrames.json` are still compared as recorded"
    - "The change is the named delta `result-trimmed-once` in `golden/runner/deltas.json`. No recorded golden file is edited, and a count test pins the recorded strings it moves (5 result strings in 4 cases and 11 error-handler texts in 10 cases at planning)"
    - "The todo is in `.planning/todos/completed/` with a `## Resolution (2026-11-29)` section, and `pnpm planning-gates` is 12/12"
  artifacts:
    - path: "src-tauri/crates/gamelib-launch/src/runner/stream.rs"
      provides: "`ChunkWindow::trimmed_text`, the window joined with nothing and trimmed once, with unit tests"
      contains: "fn trimmed_text"
    - path: "src-tauri/crates/gamelib-launch/src/runner/call_runner.rs"
      provides: "the chunk callback keeps each chunk raw, and `settle` answers each stream's `trimmed_text`"
      contains: "trimmed_text"
    - path: "src-tauri/crates/gamelib-launch/tests/chunk_oracle/mod.rs"
      provides: "the test-side derivation of the recorded (per-chunk trim) and new (trim once) forms from a case's chunks"
      contains: "fn js_trim"
    - path: "src-tauri/crates/gamelib-launch/tests/golden_runner.rs"
      provides: "the WANT-side rewrite of helper results and error-handler texts, and the count pin"
      contains: "result-trimmed-once"
    - path: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json"
      provides: "named delta `result-trimmed-once`"
      contains: "result-trimmed-once"
    - path: "src-tauri/crates/gamelib-launch/tests/runner_real.rs"
      provides: "real-pipe tests: a token split across two reads keeps its space on each stream, line breaks survive"
      contains: "Alpha Game"
    - path: ".planning/todos/completed/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (2026-11-29)"
  key_links:
    - from: "call_runner.rs `chunk_callback` (one per run, helper and game class)"
      to: "stream.rs `ChunkWindow::push_raw`"
      via: "lock(window)"
      pattern: "push_raw"
    - from: "call_runner.rs `Run::settle`"
      to: "`ExecResult.stdout` / `ExecResult.stderr`"
      via: "ChunkWindow::trimmed_text"
      pattern: "trimmed_text"
    - from: "ExecResult over `launch_runner_call`"
      to: "src/backend/runnerAdapter.ts `isExecResult`, then the store managers' `JSON.parse(stdout)` (nile/library.ts, gog/library.ts, gog/user.ts, legendary/library.ts)"
      via: "rustInvoke reply"
      pattern: "JSON.parse"
---

<objective>
Close the todo `2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md` (severity
minor) by taking the fix it proposed: the result joins the raw chunks and trims once. Record that as one deliberate change
in `golden/runner/deltas.json`.

Where the code stands at HEAD `d4db04823` (measured while planning):

- The TS runner the todo names (`src/backend/commandRunner.ts:513`) was deleted in 88.2-24 (`686537757`). The defect
  lives on in Rust, because the port replayed the golden as recorded (D-20). `call_runner`'s `chunk_callback`
  (`src-tauri/crates/gamelib-launch/src/runner/call_runner.rs`) stores every chunk in the `ChunkWindow` through the
  window's trimming push (`stream.rs`). `Run::settle` then answers stdout joined with `""` and stderr joined with `"\n"`.
  The error-handler text in `execute` and `execute_game` is both windows joined with `""`.
- The todo's own note "a line-oriented reply is unaffected" is wrong for stdout. A per-chunk trim takes off the newline
  that ends each read, and the `""` join glues the lines together. `runner_real.rs`
  `stderr_chunks_join_with_a_newline_and_stdout_chunks_with_nothing` pins `o1o2` from a real two-read child.
  The recorded `runner-transcript-gog-download-interleaved` result reads `progress 1/30progress 2/30...`.
  On stderr the same cut inserts a newline: a token split at a space becomes two lines.
- The sibling runners already keep chunks raw: `wine_command.rs` and `spawn_async.rs` push raw and join with `""`.
- No TS code changes. Every `callRunner` result consumer either `JSON.parse`s stdout (nile/library.ts, gog/library.ts,
  gog/user.ts, legendary/library.ts, signInProbe/classify.ts) or substring-matches stderr (gog/library.ts `includes`,
  legendary/games.ts `includes` and a `/^.*ERROR:.*$/gm` match). Interior whitespace does not hurt any of these, and a
  restored space or line break makes each of them correct. None of the `stdout.split('\n')` sites in `src/backend` is a
  `callRunner` consumer (checked: the Steam and filesystem ones run other processes).

The fix, chosen by the planner:

- The window keeps every chunk as the pipe delivered it. The window's trimming push loses its only caller, so it is
  removed.
- `ExecResult.stdout` and `ExecResult.stderr` are each the window joined with `""` and trimmed once at both ends, by the
  JS trim set the window already used (`is_js_space`). A new `ChunkWindow::trimmed_text` does this.
- The error handler is given the raw window text, stdout then stderr. That is the existing `join("")` code, which now
  reads raw chunks. Its Legendary traceback rule is line-scoped: the TS regex `legendary.*\.py` cannot cross a line
  terminator. The raw text carries the child's own line ends, so this is the input that rule was written for.
- The window size (50 chunks) is not touched. Changing it is 261129-adt's work.

Purpose: a store CLI reply that a pipe happens to cut mid-token reaches its parser intact. That covers a game title in a
library JSON, and multi-line stdout keeps its line breaks.
Output: the fix in `stream.rs` and `call_runner.rs`, a test-side chunk oracle with a WANT-side rewrite, a count pin and
the `result-trimmed-once` delta in the golden replay, real-pipe tests in `runner_real.rs`, and the todo, moved with a
Resolution.

Ordering: `depends_on: []`. Several siblings share files with this plan, and the coordinator serializes on shared files:

- 261129-adt (window counted in bytes) edits `stream.rs`, `call_runner.rs`, `deltas.json` and probably `golden_runner.rs`
  and `runner_real.rs`. It should land after this item, so that its byte window is counted over raw chunks and it
  re-pins this item's counts. This item is filed first in the batch.
- 261129-adq's folded PowerShell runner-form todo edits `call_runner.rs` `powershell_command` and may add a delta. It is
  independent of this change and may land either side.
- 261129-ads (`runnerAdapter.ts`) and 261129-adu (`wine_command.rs`) share no file with this plan.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md

Planner hooks applied to this quick item:
- API coverage: no external API is in scope, and the probe needs a phase, so it was skipped.
- Assumption-delta: it needs a phase number, so it was skipped.
- Schema push: no ORM files are in scope, so it was skipped.
- Security: the `<threat_model>` below is at ASVS level 1, blocking on high.

Repo conventions (`Skill("gamelib-conventions")`):
- Formatter: every path this plan writes is Rust or prettier-ignored. Measured 2026-11-29 with `npx prettier --file-info`:
  - `stream.rs` reports `{ "ignored": false, "inferredParser": null }`: prettier has no parser for Rust, so
    `cargo fmt --check` is the formatter gate for the `.rs` files.
  - `golden/runner/deltas.json` and `.planning/**` report `{ "ignored": true, "inferredParser": null }`.
  - No task carries a prettier check, because it would be a green that proves nothing.
- Spawns: `runner_real.rs` already runs every child through `SpecProcRunner` on a fresh `FakeHome`. The new tests use its
  existing `Rig` and add no spawn site and no real-profile arm, because the defect does not depend on the profile.
- This is Windows; CI is ubuntu, macOS and Windows (`.github/workflows/rust-test.yml`). `runner_real.rs` is
  `#![cfg(unix)]`, and this machine has no Linux target or WSL distro, so its edits compile and run only in CI. Every
  other check runs here.

<interfaces>
Symbols at HEAD d4db04823. If adq landed first, find them again by symbol name, not by line.

From src-tauri/crates/gamelib-launch/src/runner/stream.rs:
- module doc (:1-3) "the 50-chunk window the result is built from"
- `pub const WINDOW_CHUNKS: usize = 50;` (:189)
- `pub struct ChunkWindow { chunks: VecDeque<String> }` (:194)
- `pub fn push_raw(&mut self, chunk: &str)` (:204)
- `pub fn push_trimmed(&mut self, chunk: &str)` (:213), which calls `chunk.trim_matches(is_js_space)`. Its only caller is
  call_runner.rs:484, and its only test is `a_trimmed_push_strips_js_whitespace_and_keeps_a_blank_chunk_as_a_place` (:250)
- `pub fn join(&self, separator: &str) -> String` (:218), also used by wine_command.rs and spawn_async.rs (keep it)
- `use gamelib_log::format::is_js_space;` (:15)

From src-tauri/crates/gamelib-launch/src/runner/call_runner.rs:
- module doc (:1-4) "a result built from the last 50 chunks"
- `RunnerCallArgs.log_sanitizer` doc (:141-142) "the observer and the result window always get the raw chunk"
- `fn chunk_callback(targets, sanitizer, log, output, stdout, stderr) -> ChunkSink` (:459-486), with its doc at
  :456-458, and the window push at :484
- `Run::execute` builds `joined` from `lock(&self.stdout).join("")` and `lock(&self.stderr).join("")` for
  `self.error_handler(&joined)` (:579-584)
- `Run::settle` (:595-614): `stdout: lock(&self.stdout).join("")`, `stderr: lock(&self.stderr).join("\n")`, and the
  doc "anything else is the windows' text"
- `Run::execute_game` builds the same `joined` (:700-705). The game tail calls `chunk(Pipe::Stdout, text)` for each read
  of the capture file, so a game goes through the same `chunk_callback`
- unit tests (:1395-1474): `a_gog_token_reaches_the_log_sanitized_while_the_stream_and_the_window_get_it_raw` builds a
  `chunk_callback` over `one_runner_writer()` and a `Recorded` sink. Copy that shape.

From src-tauri/crates/gamelib-launch/tests/golden_runner.rs:
- file doc (:1-34); `mod log_oracle; mod ps_oracle;` (:36-37)
- `struct ScriptChunk { stream: String, text: String }` (:119); `Step.chunks: Vec<ScriptChunk>` (:129);
  `Case.script: Vec<Step>` (:205); `class_of(&case.call_site) == "game"` gives `is_game` (:745)
- `merged` closure (:942-953) and its comment, which says "the helper's per-chunk trim"
- the result loop (:970-1006). The non-spawn-error branch clones `want`, and for a game sets
  `want["stdout"] = fold_text(printed.trim())` with the comment "(trimmed as the window trims it)" (:988-998)
- `want_seq` (:1109-1132): an `errorHandler` entry becomes `["error", merged(error) | "<spawn failure>", appName, runner]`
- `deltas_json_names_each_delta_with_a_reason` (:1603-1620) lists the nine delta names
- count-pin pattern to copy: `the_launch_form_delta_rewrites_the_recorded_game_lines` (:1505)

From src-tauri/crates/gamelib-launch/tests/runner_real.rs (unix only):
- `Rig::new(prefix)`, `rig.args(script, abort_id, observe) -> RunnerCallArgs`, `rig.run(args, sink).await -> ExecResult`,
  `Observer::new()`, `observer.stdout_chunks()`
- `stderr_chunks_join_with_a_newline_and_stdout_chunks_with_nothing` (:326-336) asserts `stderr == "e1\ne2"` and
  `stdout == "o1o2"`
- `a_sixty_chunk_transcript_keeps_the_last_fifty_reads` (:340-366) builds `kept` as the last 50 seen chunks each
  `.trim()`ed, joined with `""`, and checks `!result.stdout.contains("line1line2")`

Recorded strings the new rule moves, measured over `cases.json` and `expected/` with a Node script at planning
(C:\Users\grays\AppData\Local\Temp\claude\2f6e8dfcaaa4e29a\c15d02d4-6898-448f-bcba-c319fc7f4286\scratchpad\adr\measure.js,
which the scratchpad may have lost; the Rust count test is the authority). 68 helper cases and 24 game cases were
measured, and no recorded string matched two steps whose new forms differ:
- Result strings, 5 in 4 cases:
  - `commandRunner--layer-2-callrunner-characterization-66-1-mh-4-layer-2-joins-trimmed-stdout-chunks-with-and-trimmed-stderr-chunks-with-a-newline`:
    stdout `ab` becomes `a \n\n b`, and stderr `x\ny` becomes `x \n y`
  - `runner-transcript-legendary-install-progress`: stdout
  - `runner-transcript-gog-download-interleaved`: stdout
  - `runner-transcript-nile-json-split`: stdout
- Error-handler texts, 11 in 10 cases: `runner-tracer-legendary-list`, the in-flight-dedup observer case, the
  characterization case above, `runner-dedup-joined-one-spawn`, `runner-dedup-observer-neither-joins-nor-registers` (2),
  `runner-transcript-legendary-install-progress`, `runner-transcript-gog-download-interleaved`,
  `runner-transcript-nile-json-split`, `runner-pairwise-003` and `runner-pairwise-005`. For example, `out-1err-1`
  becomes `out-1\nerr-1\n`.

Baselines on this machine at HEAD d4db04823, measured 2026-11-29:
- `cd src-tauri && cargo test -p gamelib-launch --test golden_runner`: 19 passed
- `cd src-tauri && cargo test -p gamelib-launch --lib runner::`: 66 passed
- `pnpm -s planning-gates`: `12/12 planning gates passed.`
- `rustup` has `1.99.1-x86_64-pc-windows-msvc`, and the only installed target is `x86_64-pc-windows-msvc`
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A JSON reply split at a space inside a string keeps the space, end to end through call_runner (chunk window to golden replay)</name>
  <files>src-tauri/crates/gamelib-launch/src/runner/stream.rs, src-tauri/crates/gamelib-launch/src/runner/call_runner.rs, src-tauri/crates/gamelib-launch/tests/chunk_oracle/mod.rs, src-tauri/crates/gamelib-launch/tests/golden_runner.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json</files>
  <precondition>`cd src-tauri && cargo test -p gamelib-launch --test golden_runner` and `cd src-tauri && cargo test -p gamelib-launch --lib runner::` both pass before any edit. Record their counts as this task's baselines, because a sibling that landed first (adq) may have moved them from the 19 and 66 measured at planning.</precondition>
  <behavior>
    - The `runner-transcript-nile-json-split` replay answers stdout `{"games": [{"title": "Alpha Game", "id": "a1"}, {"title": "Beta Quest", "id": "b2"}]}`, and its error-handler text is the three raw chunks joined, ending in `\n`
    - Every helper case's expected stdout, stderr and error-handler text is derived from its own recorded chunks by the oracle. The 5 result strings and 11 error-handler texts listed in the interfaces move; every other recorded string is compared as written
    - `ChunkWindow::trimmed_text` over the chunks `{"t": "Alpha ` and `Game"}` plus a newline answers `{"t": "Alpha Game"}`
    - `trimmed_text` trims the JS set once, at the ends only: chunks U+FEFF plus ` a` plus newline, then a lone newline, then `b ` plus U+0085, answer `a`, two newlines, `b ` and U+0085 (U+FEFF is JS whitespace, U+0085 is not), and the window length is 3
    - A `chunk_callback` fed `Alpha ` then `Game` on stdout and `err ` then a newline-terminated `tail` on stderr leaves windows whose `trimmed_text` is `Alpha Game` and `err tail`
    - The window still keeps the last 50 chunks oldest first (the existing test is unchanged)
  </behavior>
  <action>
    The aim is the todo's own fix: the result joins the raw chunks and trims once. Work RED first, through the golden
    replay.

    1. Write the WANT side (RED).
       - Create `tests/chunk_oracle/mod.rs`. Model its doc header on `tests/log_oracle/mod.rs`: what the TS recorded, what
         Rust now answers, that the recorded files stay as the TS wrote them, and that this module calls no function of
         the crate under test or of the log crate, so a replay compares two derivations. Add `#![allow(dead_code)]` if
         needed.
       - Write the rules out independently:
         - `js_trim(&str) -> &str` strips, at both ends, the JS WhiteSpace and LineTerminator set: U+0009 to U+000D,
           U+0020, U+00A0, U+1680, U+2000 to U+200A, U+2028, U+2029, U+202F, U+205F, U+3000 and U+FEFF. Do not reuse the
           production predicate.
         - A window of the last 50 texts per stream. Write the literal 50 here; do not import the production constant.
         - A `Forms` built from one step's chunks, given as (is_stdout, text) pairs in recorded order:
           - The recorded TS forms. `stdout` is each windowed stdout text js-trimmed and joined with `""`. `stderr` is each
             windowed stderr text js-trimmed and joined with a newline. `error` is the trimmed stdout texts joined with
             `""`, followed by the trimmed stderr texts joined with `""`.
           - The new forms. `stdout` is js_trim of the windowed stdout texts concatenated, and `stderr` is the same over
             stderr. `error` is the windowed stdout concatenation followed by the windowed stderr concatenation, untrimmed.
         - A rewrite function. Given every step's `Forms` and one recorded string of one kind (stdout, stderr or error), it
           collects the distinct new forms of the steps whose recorded form equals that string. None means the string is
           returned unchanged, because it is a failure message and not window text. One means that new form is returned.
           More than one is an `Err` naming the ambiguity.
         - Unit tests: the nile split, the U+FEFF/U+0085 ends, and an ambiguous pair refused.
    2. Wire the oracle into `golden_runner.rs`, for helper cases only (`!is_game`; game cases keep `game-merged-streams`).
       - Add `mod chunk_oracle;` next to the other two.
       - In the result loop, a recorded result with neither `error` nor `abort` gets `want["stdout"]` and `want["stderr"]`
         rewritten. Apply this after `verbatim_results`.
       - In `want_seq`, an `errorHandler` entry's error is rewritten before `merged`. A spawn failure still becomes
         `<spawn failure>`.
       - Return an ambiguity as the case's `Err`.
       - In the game branch, replace `str::trim` on `printed` with `chunk_oracle::js_trim`, so the WANT side has one trim
         rule. Reword its comment to "trimmed once, as every result is".
       - Reword the `merged` comment so it names the TS per-chunk trim the golden recorded, not a current Rust behaviour.
       - Add a file-doc paragraph for the `result-trimmed-once` delta in the voice of the existing ones.
       - Add `"result-trimmed-once"` to the list in `deltas_json_names_each_delta_with_a_reason`.
       - Add a count pin modelled on `the_launch_form_delta_rewrites_the_recorded_game_lines`. Name it
         `the_trim_once_delta_moves_the_recorded_results`, with constants `TRIM_ONCE_RESULT_STRINGS` (5, in 4 cases) and
         `TRIM_ONCE_ERROR_TEXTS` (11, in 10 cases). It walks every non-direct helper case's `result.json` and
         `calls.json`, counts the strings the rewrite changes, and asserts the nile-json-split stdout contains
         `"Alpha Game"` and `"Beta Quest"`.
       - If the counts differ from the planning measurement, pin what the test measures and record both numbers in the
         SUMMARY with the reason.
    3. Add the `result-trimmed-once` entry, last, to `tests/fixtures/golden/runner/deltas.json`, in the voice of
       `general-log-launch-form`. Keep the file valid JSON. It states:
       - Quick 261129-adr and the todo name.
       - What the TS did: trimmed each chunk, joined stdout with `""` and stderr with a newline. So a token split at a
         space lost the space on stdout and gained a newline on stderr, and stdout read in more than one chunk lost its
         line breaks. Cite the `runner-transcript-nile-json-split` and `runner-transcript-gog-download-interleaved`
         recordings.
       - What Rust answers now: raw chunks in the window, each stream joined with `""` and trimmed once by the JS trim
         set, and the error handler given the raw stdout window text followed by the stderr one, so the line-scoped
         Legendary traceback rule sees the child's line ends.
       - That `onOutput`, the writers and the 50-chunk window are unchanged.
       - That the recorded files stay as the TS wrote them, and the replay derives the expected strings from each case's
         recorded chunks through `tests/chunk_oracle/mod.rs`, which calls no function of the crate under test.
       - That game-class cases stay under `game-merged-streams`.
       - The pinned counts.
    4. Run `cargo test -p gamelib-launch --test golden_runner`. `golden_runner_replays_every_case` must FAIL and name the
       moved cases, `runner-transcript-nile-json-split` among them (got `AlphaGame`, want `Alpha Game`). Keep the first
       failure lines for the SUMMARY. This is the RED step and the guard mutation in one.
    5. Fix the production code (GREEN).
       - In `stream.rs`, remove the `ChunkWindow` method that trims each chunk as it is pushed, and replace its unit test.
         Add `pub fn trimmed_text(&self) -> String`: the window oldest first, joined with nothing, then trimmed at both
         ends by `is_js_space`. Add the two behaviour tests above, and update the module doc and the `ChunkWindow` doc
         (raw chunks; the result trims the joined text once).
       - In `call_runner.rs`, make `chunk_callback` push each chunk raw. Make `settle` answer
         `lock(&self.stdout).trimmed_text()` and `lock(&self.stderr).trimmed_text()`.
       - Leave both `joined` error-handler texts as they are, and add one comment line saying they are the raw window
         text the line-scoped rules read.
       - Update the module doc and the `settle` and `chunk_callback` docs. Add the `chunk_callback` unit test above,
         copying the shape of the gog-token test.
    6. Run golden_runner and `--lib runner::` again, then clippy and fmt.

    Do not touch `WINDOW_CHUNKS`, the window's chunk counting, `wine_command.rs`, `spawn_async.rs` or any TS file. Do not
    edit any file under `golden/runner/expected/`, `cases.json` or `MANIFEST.json`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-launch --test golden_runner   # 19 at planning, so the precondition baseline + the chunk_oracle unit tests + the count pin. RED first: before step 5 golden_runner_replays_every_case fails naming runner-transcript-nile-json-split [GUARD MUTATION: pushing each chunk trimmed again makes it fail]</automated>
    <automated>cd src-tauri && cargo test -p gamelib-launch --lib runner::   # 66 at planning; the per-chunk-trim test is replaced, and the trimmed_text and chunk_callback tests are added</automated>
    <automated>test "$(cat src-tauri/crates/gamelib-launch/src/runner/stream.rs src-tauri/crates/gamelib-launch/src/runner/call_runner.rs | grep -v '^\s*//' | grep -c 'push_trimmed')" -eq 0   # [HEAD=5 EXPECT==0]</automated>
    <automated>test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/src/runner/call_runner.rs | grep -c 'trimmed_text()')" -ge 2   # settle's two streams, plus the chunk_callback unit test [HEAD=0 EXPECT>=2]</automated>
    <automated>test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/tests/chunk_oracle/mod.rs | grep -c 'gamelib_')" -eq 0   # the oracle calls nothing in the workspace crates [EXPECT==0]</automated>
    <automated>grep -c '"result-trimmed-once"' src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json && node -e "JSON.parse(require('fs').readFileSync('src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json','utf8'))"   # [HEAD=0 EXPECT==1], and the file is valid JSON</automated>
    <automated>out=$(git status --porcelain -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/expected src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/cases.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/MANIFEST.json) && test "$(printf '%s' "$out" | grep -c .)" -eq 0   # no recorded runner golden edited; a failing git stops the chain instead of reading as clean</automated>
    <automated>test "$(cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets --message-format=short 2>&1 | grep -c warning)" -eq 0   # [EXPECT==0]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit 0. This is the formatter gate for the .rs files: prettier has no parser for Rust (--file-info reports "inferredParser": null), and deltas.json is prettier-ignored, so no prettier check is carried</automated>
  </verify>
  <done>
    - golden_runner and `--lib runner::` pass with the new tests, and the RED failure text is recorded for the SUMMARY.
    - The nile-json-split replay answers `Alpha Game` and `Beta Quest`.
    - The count pin holds, and `deltas.json` names `result-trimmed-once` with its reason.
    - No recorded golden file changed.
    - Clippy reports 0 warnings and fmt is clean.
    - One commit holds the task (`fix(quick-261129-adr): ...`).
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: A real child whose token is split across two pipe reads keeps its space on both streams (runner_real.rs)</name>
  <files>src-tauri/crates/gamelib-launch/tests/runner_real.rs</files>
  <behavior>
    - A real `/bin/sh` child that prints `{"title": "Alpha ` on stdout, sleeps 0.3 s, then prints `Game"}` and a newline answers stdout `{"title": "Alpha Game"}`. The test first asserts that the observer saw at least two stdout chunks, so it cannot pass on a single read
    - The same shape on stderr (`err `, sleep, `tail` and a newline) answers stderr `err tail`
    - The existing two-read child (`echo e1 >&2; sleep 0.3; echo e2 >&2; echo o1; sleep 0.3; echo o2`) answers stderr `e1\ne2` and stdout `o1\no2`
    - The sixty-read transcript's stdout equals the last 50 seen chunks concatenated and trimmed once, still ends with `line60`, and when more than 50 reads were seen it does not start with `line1` followed by a newline
  </behavior>
  <action>
    Update the unix-only real-children twins to the trim-once rule from Task 1.
    - Rename `stderr_chunks_join_with_a_newline_and_stdout_chunks_with_nothing` to
      `each_stream_is_its_reads_joined_as_read_and_trimmed_once`, and assert `stdout == "o1\no2"`. stderr stays `e1\ne2`.
    - In `a_sixty_chunk_transcript_keeps_the_last_fifty_reads`, build the expected text as the last 50 seen chunks
      concatenated, then `.trim()` once. On this ASCII output the Rust trim and the JS trim agree. Replace the
      `line1line2` check with "does not start with `line1` followed by a newline" when more than 50 reads were seen.
      Update the comment above it, which still describes the per-chunk trim.
    - Add `a_token_split_across_two_reads_keeps_its_space_on_each_stream`. Use the existing `Rig`, `Observer` and
      `rig.args(script, abort_id, true)`. The script uses `printf` with a 0.3 s sleep between the two halves on each
      stream, written as a Rust raw string so the JSON quotes need no escaping. Assert the observer saw at least two
      stdout chunks, then assert the stdout and stderr above and `result.error == None`.
    - Update the file's doc line 3 ("the stderr join") to name the trim-once rule.

    This file compiles only on unix. This machine has no Linux target and no WSL distro, so the ubuntu and macOS legs of
    `rust-test.yml` are its gate. Mirror the exact helper signatures already used in the file, and add no import that
    the file does not already have. Then run the whole crate here, which proves Task 1 left nothing else red on Windows.
    Afterwards run `graphify update .`. It is AST-only, `graphify-out/` is gitignored, and it is not a gate.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-launch   # the whole crate reports 0 failed on this Windows machine (runner_real.rs compiles to an empty test binary here); its edits are gated by the ubuntu/macOS legs of rust-test.yml</automated>
    <automated>grep -q 'fn a_token_split_across_two_reads_keeps_its_space_on_each_stream' src-tauri/crates/gamelib-launch/tests/runner_real.rs && grep -qF '"o1\no2"' src-tauri/crates/gamelib-launch/tests/runner_real.rs   # the new test and the restored line break are in the file [HEAD=absent EXPECT=both present]</automated>
    <automated>test "$(grep -v '^\s*//' src-tauri/crates/gamelib-launch/tests/runner_real.rs | grep -c '"o1o2"')" -eq 0   # the glued form is no longer asserted [HEAD=1 EXPECT==0]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit 0 (rustfmt formats cfg(unix) files too). Rust has no prettier parser (--file-info: "inferredParser": null), so no prettier check is carried</automated>
  </verify>
  <done>
    - `runner_real.rs` asserts the trim-once rule on real pipes: the restored line break, the space kept across two reads on each stream, and the 50-read window text trimmed once.
    - The whole crate passes on Windows.
    - The SUMMARY says the unix tests ran only in CI.
    - One commit holds the task (`test(quick-261129-adr): ...`).
  </done>
</task>

<task type="auto">
  <name>Task 3: Move the todo to completed with a Resolution</name>
  <files>.planning/todos/pending/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md, .planning/todos/completed/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md</files>
  <action>
    `git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/` under the same filename. Keep its
    frontmatter as written, then append a `## Resolution (2026-11-29)` section. Match the voice and line wrap of
    `.planning/todos/completed/2026-11-27-running-command-line-in-gamelib-log-carries-the-runner-path-and-env-diff.md`.
    The section states:

    - **Where the defect was.** `commandRunner.ts` was deleted in 88.2-24 (`686537757`). The Rust runner replayed the
      golden as recorded (D-20), so the defect lived on in `call_runner`'s chunk window.
    - **A correction to the Problem.** "A line-oriented reply is unaffected" was wrong for stdout. A reply read in more
      than one chunk lost the line breaks between them. Cite `runner_real.rs`'s old `o1o2` assertion and the
      gog-download-interleaved recording. On stderr, a split at a space gained a newline.
    - **The fix.**
      - The window keeps raw chunks.
      - `ExecResult.stdout` and `stderr` are each the window joined with nothing and trimmed once by the JS trim set
        (`ChunkWindow::trimmed_text`).
      - The error handler gets the raw stdout window text followed by the stderr one. Say why: the line-scoped Legendary
        traceback rule.
      - `onOutput`, the log writers and the 50-chunk window are unchanged. The window's counting is 261129-adt's.
    - **Callers checked.** The TS consumers either `JSON.parse` stdout or substring-match stderr: nile/library.ts,
      gog/library.ts, gog/user.ts, legendary/library.ts, legendary/games.ts and signInProbe/classify.ts. A restored space
      or line break helps each of them, and none splits a runner result by line.
    - **The tests.**
      - The `result-trimmed-once` delta and its pinned counts (from Task 1's SUMMARY notes).
      - The RED failure text.
      - The 66.1 MH-4 characterization case, which recorded the old join and is now moved on purpose.
      - The real-pipe tests in `runner_real.rs`, which run in CI only.
    - **The fix commits, by subject.**
    - **No live-app run was made.**

    Do not edit `.planning/STATE.md` or any other todo. The quick-batch orchestrator owns STATE.
  </action>
  <verify>
    <automated>test ! -e .planning/todos/pending/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md && grep -c '^## Resolution (2026-11-29)' .planning/todos/completed/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md   # [HEAD=missing EXPECT==1]</automated>
    <automated>pnpm -s planning-gates 2>&1 | grep -c '^12/12 planning gates passed.$'   # [HEAD=1 EXPECT==1]</automated>
    <automated>out=$(git status --porcelain -- .planning/todos/pending/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md .planning/todos/completed/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md) && test "$(printf '%s' "$out" | grep -c .)" -eq 0   # after the commit, both sides of the move are committed. Both paths are under .planning/, which is prettier-ignored (measured), so no prettier check is carried</automated>
  </verify>
  <done>
    - The todo is in completed/ with a Resolution that covers the fix, the correction, the callers checked and the tests.
    - `pnpm planning-gates` is 12/12.
    - One commit holds the move.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| store CLI output -> ExecResult -> TS parser | A store CLI's stdout and stderr (legendary, gogdl, nile, comet, a sideload script) are untrusted text. They cross the runner into the `ExecResult` that the store managers `JSON.parse` and substring-match. |
| test oracle -> replay verdict | The replay's expected strings must come from a derivation independent of the production code, or the replay proves nothing. |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261129-adr-01 | Tampering | `ExecResult.stdout` / `stderr` built from per-chunk-trimmed windows: a reply cut mid-token reaches the parser altered (`AlphaGame`; glued lines) | low | mitigate | Task 1: raw window plus `trimmed_text`. The golden replay derives every helper result from its recorded chunks, and Task 2 proves it on real pipes on both streams. |
| T-261129-adr-02 | Tampering | `tests/chunk_oracle/mod.rs` WANT-side derivation | medium | mitigate | The oracle calls nothing in the workspace crates (grep gate EXPECT==0), no recorded golden file is edited (git status gate), the rewrite refuses an ambiguous match, the count pin fixes how many recorded strings move, and the RED run before the fix is the guard mutation. |
| T-261129-adr-03 | Spoofing | error-handler input now carries the child's line ends, so the line-scoped Legendary traceback rule no longer matches across a former chunk boundary | low | accept | This is the rule's documented semantics (the TS regex's `.` stops at a line terminator). A real Legendary traceback names `legendary/...py` on one line. The ignore list, folder-deleted and credentials rules are substring checks, and whitespace does not affect them. |
| T-261129-adr-04 | Denial of service | memory held by the result window | low | accept | Unchanged: 50 chunks of up to 64 KiB each. `trimmed_text` allocates the joined string once per result, as `join` did. The window rule itself belongs to 261129-adt. |
| T-261129-adr-05 | Information disclosure | result text reaching logs through callers that log stdout or stderr | low | accept | The result holds the same characters the observer and the log writers already receive raw. Only whitespace the old trim dropped is kept, and nothing new reaches `gamelib.log`. |
| T-261129-adr-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded. Every crate used is already a dependency, so the legitimacy gate has nothing to check. |
</threat_model>

<verification>
- `cd src-tauri && cargo test -p gamelib-launch` passes (the whole crate, run in Task 2). `--test golden_runner` and
  `--lib runner::` each pass with their new tests, and golden_runner failed RED before the production change.
- `cargo +1.99.1 clippy -p gamelib-launch --all-targets` reports 0 warnings, and
  `cargo fmt -p gamelib-launch --check` exits 0.
- No file under `golden/runner/expected/`, `cases.json` or `MANIFEST.json` changed.
- `runner_real.rs` is gated by the ubuntu and macOS legs of `rust-test.yml`. The SUMMARY says it did not run here.
- `pnpm -s planning-gates` prints `12/12 planning gates passed.`
</verification>

<success_criteria>
- A store CLI reply that a pipe cuts inside a token, at a space, reaches its TS parser with the space. Multi-line stdout
  read in several chunks keeps its line breaks, and stderr gains no newline at a chunk boundary.
- The change is one named delta with pinned counts, derived by a test-side oracle that does not call the production code.
- What `onOutput`, the log writers and the window size see is unchanged.
- The todo is closed with a Resolution.
</success_criteria>

<output>
Create `.planning/quick/261129-adr-fix-the-todo-at-planning-todos-pending-2026-11-27-call-runne/261129-adr-SUMMARY.md` when done.
</output>
