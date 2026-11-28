---
phase: quick-261128-spr
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/runner/stream.rs
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-launch/src/runner/wine_command.rs
  - src-tauri/crates/gamelib-launch/src/runner/spawn_async.rs
  - src-tauri/crates/gamelib-launch/src/lib.rs
  - src-tauri/crates/gamelib-launch/tests/runner_real.rs
  - src-tauri/crates/gamelib-launch/tests/window_oracle/mod.rs
  - src-tauri/crates/gamelib-launch/tests/golden_runner.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
  - src-tauri/crates/gamelib-launch/tests/golden_spawn_async.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/spawn_async/deltas.json
  - src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/deltas.json
  - src-tauri/crates/gamelib-launch/tests/spawn_async_real.rs
  - .planning/todos/pending/2026-11-27-runner-result-window-counts-chunks-not-bytes.md
  - .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md
autonomous: true
requirements:
  - "quick:261128-spr"
  - "todo:2026-11-27-runner-result-window-counts-chunks-not-bytes"

estimate:
  tokens: 125000
  raw_tokens: 125000
  tasks: 3
  confidence: low
  # estimate-calibration 2026-11-28: factor 1, 0 samples, confidence low. basis: fixed 25k (workflow, summary
  # template, this plan, the conventions skill, the todo) + T1 40k (stream.rs 286 lines whole, call_runner.rs
  # in three slices, wine_command.rs and spawn_async.rs slices, runner_real.rs slice, unit + real-child runs, the
  # predicted-red golden run, clippy, fmt) + T2 35k (golden_runner.rs 1474 lines in five slices, the new oracle,
  # deltas.json, golden run) + T3 25k (golden_spawn_async.rs 318 lines whole, golden_wine_launch.rs slices, two
  # deltas.json, spawn_async_real.rs slice, the whole-crate run, the todo move, planning-gates)

must_haves:
  truths:
    - "A caller of callRunner, spawnAsync or the launch wine command gets the same stdout and stderr however the operating system cut the same output into pipe reads (per D-01: the result is a function of the bytes, not of the reads)"
    - "callRunner answers each stream as its raw text trimmed once at the two ends with the JavaScript whitespace set (`is_js_space`): whitespace inside the text, including at a former read boundary, is kept, so a JSON reply printed as `Alpha` then ` Game` reads `Alpha Game` (per D-02, D-03)"
    - "callRunner's stderr is no longer per-read chunks joined with a newline: it is the raw stderr tail trimmed once; the error handler is given the trimmed stdout followed by the trimmed stderr (per D-03)"
    - "spawnAsync and the launch wine command answer the raw concatenated tail of each stream, untrimmed, as before, now under the byte cap instead of the read count (per D-04)"
    - "A result never holds more than the last 4 MiB (4,194,304 bytes) of a stream, and the cut lands on a UTF-8 character boundary (moved forward), so a reply up to 4 MiB arrives whole and an over-cap stream never panics on a mid-character slice (per D-01)"
    - "Every recorded case of golden/runner (93), golden/spawn_async (33 replayed) and golden/wine_launch still replays; no recorded fixture under expected/, cases.json or MANIFEST.json changes; the replay proves each recorded window text is the TS 50-read rule's text of the recorded chunks before it substitutes the byte rule's text, and the number of texts that change is pinned (runner 4 results + 4 error-handler texts in 4 cases, spawn_async 4, wine_launch 1) (per D-05)"
    - "golden/runner/deltas.json records the change as one deliberate delta, `result-window-byte-tail`, citing quick 261128-spr; the same key is in golden/spawn_async and golden/wine_launch deltas.json; the `chunk-boundaries` entry no longer says the quirk is kept as recorded (per D-06)"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/runner/stream.rs
      provides: "ByteWindow and WINDOW_BYTES: the raw per-stream tail a result is built from, with split-invariance, cap and trim-once unit tests"
      contains: "pub const WINDOW_BYTES: usize = 4 * 1024 * 1024;"
    - path: src-tauri/crates/gamelib-launch/tests/window_oracle/mod.rs
      provides: "the tests-side derivation of the recorded (50-read) rule and the byte rule, written without calling the crate under test"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
      provides: "the result-window-byte-tail delta and the updated chunk-boundaries entry"
      contains: "result-window-byte-tail"
    - path: .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md
      provides: "the resolved todo with a Resolution section citing quick 261128-spr"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
      to: src-tauri/crates/gamelib-launch/src/runner/stream.rs
      via: "ByteWindow::push in chunk_callback; ByteWindow::trimmed in settle and in both error-handler texts (execute, execute_game)"
    - from: src-tauri/crates/gamelib-launch/src/runner/spawn_async.rs
      to: src-tauri/crates/gamelib-launch/src/runner/stream.rs
      via: "ByteWindow::push and ByteWindow::text"
    - from: src-tauri/crates/gamelib-launch/src/runner/wine_command.rs
      to: src-tauri/crates/gamelib-launch/src/runner/stream.rs
      via: "ByteWindow::push in Shared::chunk, ByteWindow::text in Shared::answer"
    - from: src-tauri/crates/gamelib-launch/tests/golden_runner.rs
      to: src-tauri/crates/gamelib-launch/tests/window_oracle/mod.rs
      via: "mod window_oracle; recorded_trimmed / trimmed in the result and error-handler comparisons"
    - from: src-tauri/crates/gamelib-launch/tests/golden_runner.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
      via: "deltas_json_names_each_delta_with_a_reason lists result-window-byte-tail"
---

<objective>
Replace the runner's result window, which keeps the last 50 pipe reads of each stream, with a window that keeps
the last 4 MiB of each stream's raw bytes, so the text a caller parses no longer depends on where the operating
system cut the pipe. Record the change as one deliberate delta in the goldens and close the todo.

User decisions (locked; the planning context gave them, numbered here for traceability):

- D-01: a raw byte tail. The window stores the text as it arrives, with no per-read trim, and a result keeps only
  the last `WINDOW_BYTES = 4 * 1024 * 1024` bytes, cut forward to a UTF-8 character boundary. The cap sits just
  above the old worst case of 50 reads of 64 KiB (about 3.2 MiB), so a large legendary or gogdl JSON reply is not
  cut.
- D-02: the result is computed from the concatenated tail, never per read.
- D-03: callRunner trims once. It used to trim each read; the same `is_js_space` trim now runs once on the whole
  tail. Its stderr used to be the trimmed reads joined with a newline; it is now the raw stderr tail trimmed once.
- D-04: spawnAsync and the launch wine command keep raw concatenation (no trim), under the byte cap.
- D-05: the result must be identical however the same stream is split into reads. A unit test feeds one stream in
  several split patterns and asserts one answer, and a cap test crosses 4 MiB and checks that the tail is kept and
  the cut lands on a char boundary.
- D-06: the change is recorded as one delta in `golden/runner/deltas.json` in the style of the
  `general-log-paths-and-env-reduced` entry (it cites its quick id), citing quick 261128-spr, and the
  `chunk-boundaries` entry is updated.

Claude's discretion, decided here:

- How the goldens compare the new rule. The TS recorders were deleted in 88.2-24, so the goldens cannot be
  re-recorded. The plan follows the precedent `general-log-paths-and-env-reduced` set: the recorded files stay as
  the TS wrote them, and the replay derives the expected text with a tests-side oracle (`tests/window_oracle/mod.rs`,
  a sibling of `tests/log_oracle/mod.rs`) that calls nothing in the crate under test. Before substituting, the
  replay checks that the recorded value is exactly what the old 50-read rule makes of the recorded chunks, so the
  substitution can only replace window text and nothing else. Rewriting the goldens with a one-off script was
  rejected because it would leave no recorded TS text to check against. The replays already derive a game case's
  stdout from its chunks (`game-merged-streams`), so this is also the least surprising option.
- How the window is stored. The result keeps at most `WINDOW_BYTES`. The buffer is a queue of the raw reads plus a
  byte count, and a whole front read is dropped only while the reads behind it still hold `WINDOW_BYTES`. That
  keeps memory at the cap plus one read. A chatty child (a game's tailed stdout, a long download's progress) costs
  no 4 MiB copy per read. The cut to the cap happens when the result is read.
- Spread. The same delta key goes into `golden/spawn_async/deltas.json` and `golden/wine_launch/deltas.json`,
  because those goldens also hold the 50-read window (four and one cases) and each replay names the deltas it
  compares under.

Measured before planning (HEAD e448f5a0a, a Python model of both rules over every recorded case): 58 of 58
runner success results, 30 of 30 spawn_async results and 30 of 30 helper wine_launch results equal the old rule's
text of their recorded chunks. Under the byte rule the following change: 4 runner results and 4 error-handler texts
in 4 cases, 4 spawn_async results and 1 wine_launch result. Nothing else changes.

Out of scope, noted for the orchestrator: three TS doc comments still describe the old contract in words
(`src/backend/spawnAsync.ts:7`, `src/backend/launchrust/runner.ts:92` and `:127`,
`src/common/types/sidecarTransport.ts:1609`). They are prose only. The TS command runner the todo's file list
named (`src/backend/commandRunner.ts`) was deleted in 88.2-24, and no live TS code reproduces or depends on the
50-read window. The TS line parsers over results (`legendary/games.ts:912`, `nile/games.ts:161`) are at least as
correct with lines kept intact. This plan does not edit TS. The Resolution records the comments as a follow-up.

Purpose: one launcher result whose content is a property of what the child printed, on every OS and runtime.
Output: the byte window and its callers, a tests-side oracle, three updated replays and deltas files, and the
resolved todo.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@.planning/todos/pending/2026-11-27-runner-result-window-counts-chunks-not-bytes.md
@src-tauri/crates/gamelib-launch/src/runner/stream.rs
@src-tauri/crates/gamelib-launch/tests/log_oracle/mod.rs
@src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json

Load `Skill("gamelib-conventions")` before writing a `<verify>` block or touching a todo.

**The window today (HEAD, all in `src-tauri/crates/gamelib-launch/src/runner/stream.rs`, lines 188-259):**
`pub const WINDOW_CHUNKS: usize = 50;` and `pub struct ChunkWindow { chunks: VecDeque<String> }` with `new()`,
`push_raw(&mut self, chunk: &str)`, `push_trimmed(&mut self, chunk: &str)` (trims each chunk with `is_js_space`),
`join(&self, separator: &str) -> String`, `len()` and `is_empty()`, and two unit tests
(`the_window_keeps_the_last_fifty_chunks_oldest_first`,
`a_trimmed_push_strips_js_whitespace_and_keeps_a_blank_chunk_as_a_place`). `is_js_space` is
`gamelib_log::format::is_js_space` (already imported there).

**Call sites (HEAD line numbers):**
- `call_runner.rs`: `push_trimmed` at 418 (`chunk_callback`); the error-handler text
  `format!("{}{}", stdout.join(""), stderr.join(""))` at 513-517 (`execute`) and 634-638 (`execute_game`);
  `settle` answers `stdout.join("")` and `stderr.join("\n")` at 542-543; windows are built at 386-387,
  398-399 and 882-883; the unit test at 1233-1259 asserts `lock(&stdout).join("")`, and the one at 1262-1275
  builds two windows. Module doc line 4 describes the old window.
- `wine_command.rs`: `push_raw` at 227 (`Shared::chunk`); `Shared::answer` joins with `""` at 237-238; windows
  built at 303-304 and 535-536; doc prose at lines 20 and 137.
- `spawn_async.rs`: `push_raw` at 131; joins with `""` at 140-141; windows built at 121-122; doc prose at
  lines 1 and 10.
- `lib.rs:334`: a comment describing spawnAsync's answer by the old window.
- `stream.rs:3` (module doc) and 188-192 (the constant's and the struct's docs).

**The replays and how they compare the window today:**
- `tests/golden_runner.rs` replays 93 `callRunner` cases through a scripted spawn seam that delivers the recorded
  chunks (`CaseRunner::run_streamed`, about line 281). Results are compared at about lines 947-995: a spawn
  failure by shape; a game case (`is_game`) that ended on its own has `want["stdout"]` derived from its chunks as
  `fold_text(printed.trim())` with stderr empty; every other result is compared exactly as recorded. Error-handler
  texts are compared from `calls.json` at about lines 1100-1180. The `merged` closure (about 934-945) strips
  whitespace from a game case's text only. `want_result["identical"]`, when present (the 7 concurrent cases), maps
  each result index to its spawn group, which is its step index in `case.script`. `deltas_json_names_each_delta_with_a_reason`
  (about 1453) lists the delta keys. The pinned-count precedent is `REDUCED_RUNNER_LINES` and
  `the_general_log_delta_reduces_the_recorded_runner_lines` (about 1342-1384).
- `tests/golden_spawn_async.rs` compares an `Ok` answer to `result.json` exactly (about lines 154-166). A case has
  one step (`case.script[0]`), with `chunks: Vec<ScriptChunk { stream, text }>` from `tests/common/mod.rs:391-401`.
  `the_deltas_file_names_the_spawn_error_text_delta` (about 313) checks the deltas file.
- `tests/golden_wine_launch.rs` compares `want["response"]` at about lines 1176-1193. A game case's stdout is
  derived from `case.script.first()`'s chunks, and a helper case is compared as recorded. The launch deltas key
  list is at about 2026-2038. Its local `ScriptChunk`/`Step` are at about 576-591. It already declares
  `mod log_oracle;`.

**The cases whose window text changes under the byte rule (measured):**
- golden/runner: `commandRunner--layer-2-callrunner-characterization-66-1-mh-4-layer-2-joins-trimmed-stdout-chunks-with-and-trimmed-stderr-chunks-with-a-newline`,
  `runner-transcript-legendary-install-progress` (60 reads), `runner-transcript-gog-download-interleaved`,
  `runner-transcript-nile-json-split` (the per-read trim recorded `AlphaGame` for the printed `Alpha Game`). Each
  changes one result and one error-handler text.
- golden/spawn_async: `spawnAsync--createspawnasync-keeps-only-the-last-50-chunks`, `spawn-async-stdout-fifty-one`,
  `spawn-async-stderr-over-fifty`, `spawn-async-both-over-fifty-interleaved`.
- golden/wine_launch: `commandRunner--layer-2-runwinecommand-characterization-66-1-mh-4-layer-2-keeps-the-last-50-chunks-of-each-stream-memory-log-semantics-a5`.

**Gates and tools (measured at HEAD):**
- Clippy: the repo's CI runs a workspace ratchet on the pinned toolchain (`cargo +1.99.1 clippy --workspace
  --all-targets`, then `meta/clippyRatchet.cjs`), not `-D warnings`. gamelib-launch has 0 warnings on 1.99.1
  (`cargo +1.99.1 clippy -p gamelib-launch --all-targets -- -D warnings` exits 0, measured), so the scoped
  `-D warnings` run on the pinned toolchain is this crate's exact equivalent and is stricter.
- Formatter: every path this plan writes is Rust, where `npx prettier --file-info` reports
  `"ignored": false, "inferredParser": null` (no parser, so `cargo fmt` is the formatter check;
  `cargo fmt -p gamelib-launch --check` exits 0 at HEAD), or prettier-ignored (`tests/fixtures/golden/**/deltas.json`
  and `.planning/**` report `"ignored": true`). No task carries a prettier check.
- `pnpm -s planning-gates` prints `12/12 planning gates passed.` at HEAD.
- Commit hygiene: the working tree carries unrelated dirty and untracked files (`.planning/STATE.md`,
  `.planning/state.json`, a debug file, spike logs, two completed todos, a `.dxvk-cache`, humble fixtures). Stage
  only each task's own paths by name. Never `git add -A`, `git add .` or `git commit -a`. If committing through
  gsd-tools, pass `--files`, because a bare `commit "msg" path` sweeps every dirty `.planning` file.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The byte window, end to end through callRunner, spawnAsync and the wine command against real children</name>
  <files>src-tauri/crates/gamelib-launch/src/runner/stream.rs, src-tauri/crates/gamelib-launch/src/runner/call_runner.rs, src-tauri/crates/gamelib-launch/src/runner/wine_command.rs, src-tauri/crates/gamelib-launch/src/runner/spawn_async.rs, src-tauri/crates/gamelib-launch/src/lib.rs, src-tauri/crates/gamelib-launch/tests/runner_real.rs</files>
  <read_first>src-tauri/crates/gamelib-launch/src/runner/stream.rs (whole); call_runner.rs lines 1-10, 380-420, 505-545, 630-640, 1225-1280; wine_command.rs lines 15-25, 130-140, 190-245; spawn_async.rs lines 1-15, 115-145; lib.rs lines 330-338; tests/runner_real.rs lines 1-10 and 320-368</read_first>
  <behavior>
    - Split invariance (D-05): one stream, chosen to hold multi-byte characters (an accented letter, CJK, an emoji), CRLF, a tab, U+0085 (not JS space) and U+FEFF (JS space) at both ends and inside, gives the same `text()` and the same `trimmed()` whether it is pushed as one read, one char per read, in reads of 2, 3 and 5 chars, or split in two at every char boundary. `text()` equals the stream and `trimmed()` equals the stream trimmed with `is_js_space`.
    - Trim once (D-03): pushing `"  a\n"`, `"\n \n"`, `"\u{0085}b\u{FEFF}"` gives `text()` = `"  a\n\n \n\u{0085}b\u{FEFF}"` and `trimmed()` = `"a\n\n \n\u{0085}b"` (whitespace inside is kept, U+0085 is not JS whitespace, U+FEFF is). The pushes `"{\"title\": \"Alpha"` and `" Game\"}\n"` trim to `{"title": "Alpha Game"}`. An empty window gives `""` for both.
    - Cap (D-01, D-05): a stream of one `"a"` filler block of `WINDOW_BYTES` bytes, then `"é"` repeated `WINDOW_BYTES / 2 + 1` times, then `"z"`, is set up so that byte `len - WINDOW_BYTES` falls inside an `é` (assert `!stream.is_char_boundary(len - WINDOW_BYTES)`). Pushed as one read, in reads of 64 KiB (each split at the next char boundary) and in reads of 1000 bytes (same), every pattern gives the same `text()`. That text equals `&stream[cut..]`, where `cut` is the first char boundary at or after `len - WINDOW_BYTES`. It is at most `WINDOW_BYTES` long and at least `WINDOW_BYTES - 3`, and it ends with `"z"`. The front filler has been dropped from memory (a `#[cfg(test)]` accessor for the held byte count shows at most `WINDOW_BYTES` plus the largest single read).
    - Real pipe (runner_real.rs): a child printing 60 lines with sleeps answers stdout equal to exactly `line1` through `line60` joined with `"\n"`, however many reads the observer saw. A child printing `e1`, `e2` to stderr and `o1`, `o2` to stdout answers stderr `"e1\ne2"` and stdout `"o1\no2"`.
  </behavior>
  <action>
RED first: in `stream.rs`'s test module, delete the two old window tests (named in `<context>`) and write the
three behaviour tests above against the new API (they will not compile, which is the red state). In
`tests/runner_real.rs`, rewrite the two real-child tests to the new rule. The stderr-join test becomes a test that
each stream is its raw text trimmed once, with the `"o1\no2"` and `"e1\ne2"` expectations. The sixty-read test
gets a new name saying every line is answered however the pipe cut it, and asserts stdout equals the 60 lines
joined with a newline. Also update its comment and the module doc's first lines, which describe the old window.

GREEN, in `stream.rs` (per D-01, D-02):
- Delete the chunk-count window: the struct, its count constant, both push methods, `join`, `len` and
  `is_empty` (names in `<context>`). Add `pub const WINDOW_BYTES: usize = 4 * 1024 * 1024;`, written exactly so.
  Its doc says it is a per-stream byte cap, just above 50 reads of 64 KiB, so a reply the old window held whole
  is not cut.
- Add `pub struct ByteWindow` (`#[derive(Debug, Default)]`) holding `VecDeque<String>` of the raw reads and a
  `usize` byte count. It has `new()`; `push(&mut self, text: &str)`, which ignores an empty text, appends the read
  raw, then drops whole front reads while the bytes behind the front read are still at least `WINDOW_BYTES`;
  `text(&self) -> String`, which concatenates and, if longer than `WINDOW_BYTES`, keeps from the first char
  boundary at or after `len - WINDOW_BYTES` (use `str::is_char_boundary`, never a byte slice that could split a
  char); and `trimmed(&self) -> String`, which is `text()` with `trim_matches(is_js_space)` applied once.
- Its doc says it is `memoryLog` counted in bytes (quick 261128-spr): a pure function of the stream, so where the
  pipe cut it does not change a result. Add a `#[cfg(test)]` held-bytes accessor for the cap test.
- Update the module doc (line 3) to describe the byte window. Keep `is_js_space` imported, because `trimmed`
  uses it.

Per D-03, in `call_runner.rs`:
- `chunk_callback` pushes the raw read with `push`.
- `settle` answers `stdout: trimmed()` and `stderr: trimmed()`. The stderr is no longer reads joined with a
  newline.
- Both error-handler texts (`execute` and `execute_game`) become the trimmed stdout followed by the trimmed stderr,
  with no separator, the same shape as before.
- Swap the window type in the struct fields, the `chunk_callback` signature, the constructor at about line 882 and
  the two unit tests. The sanitizer test asserts `lock(&stdout).text()` equals the chunk.
- Fix module doc line 4 so it describes a result built from the last 4 MiB of each stream, trimmed once.

Per D-04:
- `wine_command.rs`: `Shared::chunk` uses `push`, and `Shared::answer` answers `text()` for both streams. Swap the
  type at the struct and both constructors, and fix the doc prose at lines 20 and 137, which still describes a
  read-count window.
- `spawn_async.rs`: the same swap, with `text()` for both streams. Fix the doc prose at lines 1 and 10.
- `lib.rs:334`: fix the comment to say the last 4 MiB of each stream, joined raw.

Then grep the crate's `src/` and `tests/` for any remaining use of the old names and fix it. The golden replays are
EXPECTED to go red after this task, on exactly the cases listed in `<context>`. Tasks 2 and 3 derive those texts.
Run the predicted-red command below and copy its three numbers into the SUMMARY. If any other test in the crate
fails, the window reached something the analysis did not predict. If it is a recorded TS golden, carry it into
Task 2 or 3 the same way (prove the recording, then derive). If it is a hand-written assertion, fix it to the new
rule and name it in the SUMMARY.

Commit only this task's six paths. The commit message says the three golden replays are red by design until the
next two commits.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib runner:: && cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test runner_real   # the tracer: unit tests of the window and the call sites, then real /bin/sh children through callRunner end to end</automated>
    <automated>grep -c 'pub const WINDOW_BYTES: usize =[[:space:]]4 \* 1024 \* 1024;' src-tauri/crates/gamelib-launch/src/runner/stream.rs   # the constant, written as the decision states it; [[:space:]] matches its one space [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -rhE 'WINDOW_CHUNKS|ChunkWindow|push_trimmed|push_raw' src-tauri/crates/gamelib-launch/src src-tauri/crates/gamelib-launch/tests | grep -c .   # the old window's names anywhere in the crate, comments included [HEAD=40 EXPECT==0]</automated>
    <automated>grep -rE '50 chunks|50-chunk|last 50' src-tauri/crates/gamelib-launch/src | grep -c .   # doc prose describing the read-count window [HEAD=8 EXPECT==0]</automated>
    <automated>grep -E '50 chunks|50-chunk|last 50|last_fifty' src-tauri/crates/gamelib-launch/tests/runner_real.rs | grep -c .   # [HEAD=4 EXPECT==0]</automated>
    <automated>grep -v '^\s*//' src-tauri/crates/gamelib-launch/src/runner/call_runner.rs | grep -cF '.join("\n")'   # settle's stderr newline join of per-read chunks [HEAD=1 EXPECT==0 GUARD MUTATION: restoring it makes runner_real's trim-once test fail on stderr, and Task 2's golden_runner fail on the joins-trimmed case]</automated>
    <automated>cd src-tauri && { cargo test -p gamelib-launch --test golden_runner golden_runner_replays_every_case 2>&1; cargo test -p gamelib-launch --test golden_spawn_async every_spawn_async_golden_replays_through_the_op 2>&1; cargo test -p gamelib-launch --test golden_wine_launch 2>&1; } | grep -nE 'cases differ from the TS golden|: answered |memory-log-semantics-a5: result is' | cut -c1-180   # PREDICTED RED, informational (not a pass/fail gate): after this task it lists one "4 of 93 cases differ" line, four spawn_async ": answered" lines (the four ids in context) and one wine_launch "a5: result is" line, and nothing else; at HEAD it lists nothing. Copy the counts into the SUMMARY. Tasks 2 and 3 make the replays green again</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit 0 [HEAD exit 0, measured; CI-pinned toolchain. GUARD MUTATION: leaving the now-unused VecDeque import or a dead accessor fails it]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit 0 [HEAD exit 0]. Every path written is Rust (no prettier parser, measured with --file-info), so no prettier check is carried</automated>
  </verify>
  <done>`ByteWindow` and `WINDOW_BYTES` replace the read-count window. The split-invariance, trim-once and cap unit tests pass. callRunner, spawnAsync and the wine command build their results from the byte tail (trimmed once for callRunner, raw for the other two). runner_real.rs proves against real pipes that 60 lines are answered whole and that a stream's internal newlines survive. No old window name or read-count prose is left in the crate's `src/`. The only red tests are the predicted golden cases (1, 4, 1). Clippy and rustfmt are clean.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The window oracle and the runner replay under the byte rule, recorded as the result-window-byte-tail delta</name>
  <files>src-tauri/crates/gamelib-launch/tests/window_oracle/mod.rs, src-tauri/crates/gamelib-launch/tests/golden_runner.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json</files>
  <read_first>tests/log_oracle/mod.rs lines 1-12 (the oracle's header style); tests/golden_runner.rs lines 1-30, 110-135, 895-1000, 1100-1160, 1340-1474; tests/fixtures/golden/runner/deltas.json (whole)</read_first>
  <behavior>
    - The oracle's recorded rule: the last 50 reads of one stream, each trimmed with the JS whitespace set, joined with a separator. Over `["{\"title\": \"Alpha", " Game\"}\n"]` joined with `""` it gives `{"title": "AlphaGame"}`. The byte rule's trimmed text of the same reads is `{"title": "Alpha Game"}`.
    - The runner replay passes all 93 cases. A success result is compared to the byte rule's text of its step's chunks, and only after the recorded result was proven to be the recorded rule's text of the same chunks.
    - A pinned count: over every helper case, exactly 4 results and 4 error-handler texts differ between the recorded rule and the byte rule, in exactly the 4 case ids named in `<context>`.
    - A guard: corrupting a recorded result of `runner-transcript-nile-json-split` (so it is no longer the recorded rule's text of its chunks) fails its replay with the provenance message, not silently.
  </behavior>
  <action>
Create `src-tauri/crates/gamelib-launch/tests/window_oracle/mod.rs` (per D-05, D-06), modelled on
`tests/log_oracle/mod.rs`.
- Header doc: the test-side oracle for the result window (quick 261128-spr). The TS recorders were deleted in
  88.2-24, so the recorded result.json and calls.json stay as the TS wrote them, and the replays derive the
  expected text here from the recorded chunks. The rules are written out independently of the production window,
  and the module calls no function of the launch crate. Use `#![allow(dead_code)]`, as log_oracle does, because
  each replay uses a subset.
- Write the two constants out as numbers: `RECORDED_WINDOW_READS: usize = 50` and
  `WINDOW_BYTES: usize = 4 * 1024 * 1024`.
- Four functions over `&[&str]` (the texts of one stream's reads, in order):
  - `recorded_trimmed(reads, separator)`: the TS callRunner rule. Take the last 50 reads, trim each with
    `gamelib_log::format::is_js_space`, join with `separator`.
  - `recorded_raw(reads)`: the TS spawnAsync and runWineCommand rule. Take the last 50 reads, join with `""`.
  - `tail(reads)`: concatenate. Over `WINDOW_BYTES`, keep from the first char boundary at or after
    `len - WINDOW_BYTES`.
  - `trimmed(reads)`: `tail`, then trim once with `is_js_space`.
- Add a `reads<'a>(chunks: impl IntoIterator<Item = (&'a str, &'a str)>, stream: Option<&str>) -> Vec<&'a str>`
  helper. It takes `(stream, text)` pairs and keeps one stream's texts, or all of them for `None`. The two
  replays each have their own chunk struct, so they map to pairs.

In `tests/golden_runner.rs`, add `mod window_oracle;`. Then:
- In the result loop's non-spawn-failure branch, for a result with neither `error` nor `abort`, take the step
  index as `want_result["identical"][index]` when that array is present, else `index`. Then:
  - For a game case, replace the existing `printed.trim()` derivation with `window_oracle::trimmed` over all of
    the step's chunks. Keep `fold_text` and the empty stderr.
  - For a helper case, first check that `want["stdout"]` equals `recorded_trimmed(stdout reads, "")` and
    `want["stderr"]` equals `recorded_trimmed(stderr reads, "\n")`. On a mismatch, return
    `Err("{id}: result {index} is not the recorded window of its chunks ...")` with both values. Then set
    `want["stdout"]` and `want["stderr"]` to `fold_text` of `trimmed` over each stream's reads.
- In the `calls.json` mapping's error-handler arm, for a helper case only and after the spawn-failure check, map
  the recorded error text through the steps of the case. When it equals one step's
  `recorded_trimmed(stdout, "") + recorded_trimmed(stderr, "")`, use that step's
  `trimmed(stdout) + trimmed(stderr)`; otherwise keep it (an exit or signal message). Leave the game case's
  `merged` comparison as it is, but fix its comment, which still blames the helper's per-chunk trim: the recorded
  text was trimmed per read by the TS, and a game's text is one stream.
- Add the pinned test `the_window_delta_changes_the_cases_it_names`, next to the general-log one, with
  `WINDOW_DELTA_RESULTS: usize = 4` and `WINDOW_DELTA_ERRORS: usize = 4`. For every non-direct helper case it
  counts the success results and the error-handler texts whose recorded-rule and byte-rule texts differ, using
  the same step mapping. It asserts the two counts and that the set of case ids is exactly the four named in
  `<context>`. It also asserts the `Alpha Game` example from `<behavior>` on the oracle directly.
- Add a guard test that loads `runner-transcript-nile-json-split`, appends one character to a stdout chunk's
  text, and asserts that `replay` returns an `Err` containing `not the recorded window`. Mutating the chunk while
  keeping the recorded result is what breaks provenance.
- Add `result-window-byte-tail` to `deltas_json_names_each_delta_with_a_reason`.
- Add a short paragraph to the file's header doc naming the delta and the oracle, in the style of the
  general-log paragraph in `tests/golden_wine_launch.rs`'s header.

In `tests/fixtures/golden/runner/deltas.json`, keep the key order and add the new key last.
- `chunk-boundaries`: replace its closing sentence, the one about the window quirk and its todo. The new sentence
  says that since quick 261128-spr the result window counts bytes, not reads (`result-window-byte-tail`), so where
  a read ends no longer changes a result, and that a unit test in `runner/stream.rs` feeds one stream in several
  splits and gets one answer.
- `game-merged-streams`: change the parenthetical that blames the helper's per-chunk trim so it says the recorded
  text is the TS per-read trim.
- New `result-window-byte-tail` entry, one string in the existing entries' register. It opens with
  `Quick 261128-spr:` and says:
  - The TS `memoryLog` kept the last 50 reads of each stream, a read being up to 64 KiB. callRunner trimmed each
    read and joined stdout with nothing and stderr with a newline, and handed the error handler both joined with
    nothing. So the parsed text depended on where the OS cut the pipe, and a per-read trim glued words across a
    cut (`runner-transcript-nile-json-split` recorded `AlphaGame` for the printed `Alpha Game`).
  - Rust keeps each stream raw as it arrives and answers its last 4 MiB (4194304 bytes, above 50 reads of
    64 KiB), cut forward to a UTF-8 character boundary. callRunner trims the whole tail once with the same JS
    whitespace set, for stdout, stderr and the error handler's text (the trimmed stdout followed by the trimmed
    stderr).
  - The TS recorders were deleted in 88.2-24, so result.json and calls.json stay as the TS wrote them. The replay
    first checks that each recorded result and error-handler text is the 50-read rule's text of the case's
    recorded chunks, then derives the expected text under the byte rule with `tests/window_oracle/mod.rs`, which
    calls no production code.
  - 4 results and 4 error-handler texts in 4 cases change, and every other window text is the same under both
    rules. The stream the observer sees and the raw entries the log writers get were never windowed and are
    compared as recorded.

Commit only these three paths.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_runner   # all of golden_runner green, the new pinned and guard tests included (it was red on 4 cases after Task 1)</automated>
    <automated>grep -c '"result-window-byte-tail"' src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json   # [HEAD=0 EXPECT>=1]</automated>
    <automated>grep -c 'filed as a todo and kept as recorded' src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json   # the chunk-boundaries closing sentence [HEAD=1 EXPECT==0]</automated>
    <automated>python3 -c "import json,sys; d=json.load(open('src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json')); print(len(d), list(d)[-1], 'Quick 261128-spr' in d['result-window-byte-tail'])"   # valid JSON, keys and citation [HEAD prints 8 general-log-paths-and-env-reduced and a KeyError; EXPECT prints "9 result-window-byte-tail True"]</automated>
    <automated>test -f src-tauri/crates/gamelib-launch/tests/window_oracle/mod.rs && { grep -v '^\s*//' src-tauri/crates/gamelib-launch/tests/window_oracle/mod.rs | grep -c 'gamelib_launch'; }   # the oracle exists and calls nothing in the crate under test, comment lines excluded [HEAD=absent EXPECT==0]. At HEAD the file test fails, so the gate is not vacuous</automated>
    <automated>grep -c '^mod window_oracle;' src-tauri/crates/gamelib-launch/tests/golden_runner.rs   # [HEAD=0 EXPECT>=1]</automated>
    <automated>out=$(git diff --stat e448f5a0a -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/expected src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/cases.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/MANIFEST.json) && test -z "$out"   # exit 0 means no recorded runner golden changed since the plan's base commit, committed or not; git's own failure also fails the gate [HEAD exit 0. GUARD MUTATION: rewriting the nile case's result.json stdout to "Alpha Game" makes it exit 1, and makes the provenance check fail]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit 0 [HEAD exit 0]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit 0 [HEAD exit 0]. Rust plus a prettier-ignored fixture (deltas.json reports "ignored": true, measured), so no prettier check is carried</automated>
  </verify>
  <done>golden_runner is green. Its 93 cases compare the byte rule's text after proving every recorded window text was the 50-read rule's text of the recorded chunks. The count of changed texts is pinned at 4 results and 4 error-handler texts in 4 named cases. A corrupted recording fails loudly. `deltas.json` holds `result-window-byte-tail`, citing quick 261128-spr, and an updated `chunk-boundaries`. No recorded runner fixture changed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: The spawnAsync and wine-launch replays under the byte rule, the whole crate green, and the todo closed</name>
  <files>src-tauri/crates/gamelib-launch/tests/golden_spawn_async.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/spawn_async/deltas.json, src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/deltas.json, src-tauri/crates/gamelib-launch/tests/spawn_async_real.rs, .planning/todos/pending/2026-11-27-runner-result-window-counts-chunks-not-bytes.md, .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md</files>
  <read_first>tests/golden_spawn_async.rs (whole, 318 lines); tests/golden_wine_launch.rs lines 1-30, 570-595, 1165-1200, 2000-2040; both deltas.json files (whole); tests/spawn_async_real.rs lines 220-242; the pending todo (whole); .planning/todos/completed/2026-11-21-gamelib-log-golden-fails-on-windows-path-separator.md lines 28-40 (the Resolution style)</read_first>
  <behavior>
    - golden_spawn_async: every replayable case passes. An `Ok` answer is compared to `tail` of its step's stdout and stderr reads, after the recorded answer was proven to be `recorded_raw` of the same reads. A pinned count of exactly 4 changed results, in the 4 spawn_async ids named in `<context>`.
    - golden_wine_launch: every case passes. A helper response with a `code` key is compared to `tail` of `case.script[0]`'s reads, after the same provenance check. A game response's stdout is `tail` of all its reads. A pinned count of exactly 1 changed response, in the one id named in `<context>`.
    - spawn_async_real: a real child printing 200 lines answers exactly those 200 lines (`line-0\n` through `line-199\n`), raw.
  </behavior>
  <action>
Per D-04, D-05 and D-06:

In `tests/golden_spawn_async.rs`:
- Add `mod window_oracle;`.
- In the `(Ok(got), None)` arm, clone `want` and take the stdout and stderr reads of `case.script[0]`. If the
  recorded `stdout` and `stderr` are not `recorded_raw` of those reads, return
  `Err("{id}: the answer is not the recorded window of its chunks ...")`. Otherwise substitute `tail` of each, then
  compare as today.
- Add a pinned test, `WINDOW_DELTA_RESULTS: usize = 4`, asserting the four ids, in the same shape as Task 2's.
- Rename `the_deltas_file_names_the_spawn_error_text_delta` to a name covering every delta, and have it also check
  `result-window-byte-tail`.
- Update the file's header (it names one documented difference, so it now names two) and the doc comment of
  `every_spawn_async_golden_replays_through_the_op`, which names the read-count windows: they are now the
  recorded windows derived under the byte rule.
- The existing `a_replay_with_a_changed_call_fails` still has to fail on a chunk fewer. With the provenance check
  it fails there, which is the intent.

In `tests/golden_wine_launch.rs`:
- Add `mod window_oracle;` beside `mod log_oracle;`.
- In the result comparison (about lines 1176-1193), for a non-game `want_response` with a `code` key, run the same
  provenance check against `recorded_raw` of `case.script.first()`'s stdout and stderr reads, then substitute
  `tail`. For the game branch, derive the stdout as `rig.norm_text(&window_oracle::tail(all reads))` in place of the
  hand-concatenated text.
- Add a pinned test, `WINDOW_DELTA_RESULTS: usize = 1`, naming the one id.
- Add `result-window-byte-tail` to the launch-deltas key list (about line 2026).
- Add a header paragraph naming the delta and the oracle.

In both deltas files, add `result-window-byte-tail` last. It opens with `Quick 261128-spr:` and says:
- spawn_async: the TS kept the last 50 reads of each stream, raw, joined with nothing. Rust keeps the last 4 MiB
  of each stream raw, cut forward to a UTF-8 boundary, so read boundaries no longer change the answer. The replay
  proves each recorded answer is the 50-read text of its recorded chunks, then derives the byte rule's text with
  `tests/window_oracle/mod.rs`. 4 recorded answers change. This is the same delta golden/runner carries.
- wine_launch: the same text for runWineCommand's launch variant, with 1 recorded response changing.

In `tests/spawn_async_real.rs`, rewrite the chatty-child test's doc comment (it names the old bound as the
golden's) and strengthen its assertion to the whole output equal to the 200 lines, raw.

Close the todo:
- `git mv` the pending todo to `.planning/todos/completed/` (same file name). Add `## Resolution (2026-11-28,
  quick 261128-spr)`, in the style of the 261127-wa3 Resolution, saying what changed: the byte window, trim once
  for callRunner, raw for the other two, the 4 MiB cap and why.
- Say how the goldens compare it: the oracle, the provenance check, the pinned counts 4+4 / 4 / 1. Note that the
  todo's "re-record the goldens" could not be done literally because the TS recorders are gone, so the replays
  derive under the documented delta instead.
- Say that the TS file the todo listed no longer exists (deleted in 88.2-24).
- List the three TS doc comments that still describe the old contract in words, with their paths and lines from
  the objective, as a follow-up that is out of this task's Rust scope.
- Leave the frontmatter as it is: completed/ is exempt from the triage gate.

Run `graphify update .` after the code changes. graphify-out is gitignored, so this is a local refresh and not
part of a commit.

Commit only this task's paths: both sides of the todo move, staged by name.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch   # THE WHOLE CRATE, golden replays and real-child tests included (the constraint's required run); green after this task, red on 4 + 1 golden cases before it</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test spawn_async_real --test golden_spawn_async --test golden_wine_launch   # the three files this task touches, named so a filtered failure is attributable</automated>
    <automated>for f in spawn_async wine_launch; do python3 -c "import json,sys; d=json.load(open(sys.argv[1])); print(len(d), list(d)[-1], 'Quick 261128-spr' in d['result-window-byte-tail'])" src-tauri/crates/gamelib-launch/tests/fixtures/golden/$f/deltas.json; done   # [HEAD: KeyError on both; EXPECT prints "3 result-window-byte-tail True" then "7 result-window-byte-tail True"]</automated>
    <automated>grep -E '50 chunks|50-chunk|last 50|last_fifty' src-tauri/crates/gamelib-launch/tests/spawn_async_real.rs | grep -c .   # [HEAD=1 EXPECT==0]</automated>
    <automated>grep -lE '^mod window_oracle;' src-tauri/crates/gamelib-launch/tests/golden_runner.rs src-tauri/crates/gamelib-launch/tests/golden_spawn_async.rs src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs | grep -c .   # files declaring the oracle module, of the three named [HEAD=0 EXPECT>=3]</automated>
    <automated>out=$(git diff --stat e448f5a0a -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/expected src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/cases.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/MANIFEST.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/spawn_async/expected src-tauri/crates/gamelib-launch/tests/fixtures/golden/spawn_async/cases.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/spawn_async/MANIFEST.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/expected src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/cases.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/MANIFEST.json) && test -z "$out"   # exit 0 means no recorded golden of the three replays changed since the base commit [HEAD exit 0. GUARD MUTATION: editing the 60-read spawn_async result.json to hold all 60 reads makes it exit 1, and fails its provenance check]</automated>
    <automated>test ! -e .planning/todos/pending/2026-11-27-runner-result-window-counts-chunks-not-bytes.md && grep -c '^## Resolution (2026-11-28, quick 261128-spr)' .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md   # [HEAD=absent EXPECT>=1]. At HEAD the pending file exists, so the first test fails</automated>
    <automated>pnpm -s planning-gates 2>&1 | grep -c '^12/12 planning gates passed.$'   # [HEAD=1 EXPECT>=1 GUARD MUTATION: a copy left in pending/ with its triage keys stripped turns todo-frontmatter-gate.py red and this prints 0]</automated>
    <automated>test -e .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md && out=$(git status --porcelain -- .planning/todos/pending/2026-11-27-runner-result-window-counts-chunks-not-bytes.md .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md) && test -z "$out"   # exit 0 after the commit means both sides of the move are committed [HEAD exits 1: the completed side does not exist, so the gate is not vacuous]. Scoped to these two paths because other todos are dirty from other work</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit 0 [HEAD exit 0]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit 0 [HEAD exit 0]. Rust, prettier-ignored fixtures and .planning only (measured with --file-info), so no prettier check is carried</automated>
  </verify>
  <done>The whole gamelib-launch crate is green: the golden replays, the real-child tests and the unit tests. spawn_async and wine_launch prove their recordings and then derive under the byte rule, with pinned counts of 4 and 1. Both of their deltas files carry `result-window-byte-tail`. spawn_async_real proves 200 lines are answered whole. No recorded fixture changed. The todo is in completed/ with a Resolution that lists the TS doc-comment follow-up. planning-gates is 12/12. Clippy and rustfmt are clean.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| child process -> Rust runner | Store CLIs (legendary, gogdl, nile), Wine commands and games write arbitrary, untrusted bytes to pipes or a capture file, at any rate and size |
| Rust runner -> TS caller | The result (stdout, stderr) crosses rustInvoke into the sidecar, and some TS callers parse it or log parts of it |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261128-spr-01 | Denial of Service | `ByteWindow` memory under a flooding or hostile child | medium | mitigate | A hard per-stream cap of `WINDOW_BYTES`. `push` drops whole front reads once the reads behind them hold the cap, so the held bytes stay at most the cap plus one read (pipe reads are at most `RUNNER_READ_CHUNK`, 64 KiB). The cap unit test pushes more than twice the cap and asserts the held count (Task 1) |
| T-261128-spr-02 | Denial of Service | CPU cost of the window for a chatty child (a game's tailed stdout, hours of download progress) | low | mitigate | No per-read copy of the window: a push is an append plus front pops, and the concatenation and cut happen once when a result is read (two or three times per run) (Task 1) |
| T-261128-spr-03 | Denial of Service | A str slice at a byte offset inside a multi-byte character panics and fails the run | medium | mitigate | The cut moves forward with `str::is_char_boundary`, and the cap test is built so the raw offset falls inside an `é`. The oracle is written separately with the same forward rule, and the replays compare the two (Tasks 1, 2) |
| T-261128-spr-04 | Tampering | The goldens (a change made to pass by editing what it is compared against) | medium | mitigate | No `expected/**`, `cases.json` or `MANIFEST.json` changes (a `git diff --stat` gate against e448f5a0a in Tasks 2 and 3). The replay proves each recorded window text is the 50-read rule's text of the recorded chunks before substituting. The oracle calls no production code, and the changed-text counts are pinned (4+4, 4, 1) |
| T-261128-spr-05 | Information Disclosure | A result now holds up to 4 MiB of a stream instead of the last 50 reads, and some TS callers log a result's stderr | low | accept | No new channel: every read already reaches the per-game log writers (sanitized) and the observer (raw) in full. The result was never sanitized and is unchanged in kind. The extra length matters only for runs that printed more than 50 reads, which were exactly the runs whose result lost text. TS callers that log a result were not audited; noted in the Resolution with the TS doc-comment follow-up |
| T-261128-spr-06 | Denial of Service | IPC payload: a result of up to 4 MiB per stream through rustInvoke | low | accept | The cap was fixed by the user decision (D-01) just above the old worst case (about 3.2 MiB per stream), so the bound barely moves. Typical replies are a few KiB |
| T-261128-spr-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded. The oracle is hand-rolled and uses only `gamelib_log`, already a dependency of the crate, so the legitimacy gate has nothing to check |
</threat_model>

<verification>
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch` (the whole crate, golden replays included) is green.
- `cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings` exits 0,
  as at HEAD. This is the crate's exact equivalent of the CI workspace ratchet, at 0 warnings.
- `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check` exits 0.
- No recorded fixture under golden/runner, golden/spawn_async or golden/wine_launch changed (`expected/`,
  `cases.json`, `MANIFEST.json`). Only the three `deltas.json` files changed.
- `pnpm -s planning-gates` reports 12/12.
- `graphify update .` was run (local, gitignored).
- Three commits, each staging only its task's paths. No unrelated dirty `.planning` file was swept in.
</verification>

<success_criteria>
- The same output split into reads any way gives the same callRunner, spawnAsync and wine-command result
  (unit-proven in `stream.rs`, real-pipe-proven in `runner_real.rs` and `spawn_async_real.rs`).
- callRunner's stdout and stderr are trimmed once, and internal whitespace survives (`Alpha Game`).
- A result holds at most the last 4 MiB of a stream, starting on a char boundary.
- The three replays compare the byte rule against untouched TS recordings through a provenance-checked oracle,
  with pinned change counts. `result-window-byte-tail` is in all three deltas files, citing quick 261128-spr, and
  `chunk-boundaries` is updated.
- The todo is in `.planning/todos/completed/` with a Resolution, including the TS doc-comment follow-up.
</success_criteria>

<output>
Create `.planning/quick/261128-spr-runner-result-window-counts-bytes-not-ch/261128-spr-SUMMARY.md` when done. Record
the three predicted-red numbers from Task 1 (expected 1, 4, 1), the final test counts of golden_runner,
golden_spawn_async and golden_wine_launch, any test that failed outside the predicted set and how it was handled,
and the TS doc-comment follow-up (paths and lines) for the orchestrator to file or fold into a later task.
</output>
