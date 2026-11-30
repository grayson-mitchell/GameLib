---
phase: quick-261129-adt
plan: 01
type: execute
wave: 2
depends_on: ["261129-adr"]
files_modified:
  - src-tauri/crates/gamelib-launch/src/runner/stream.rs
  - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
  - src-tauri/crates/gamelib-launch/src/runner/mod.rs
  - src-tauri/crates/gamelib-launch/tests/golden_runner.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json
  - src-tauri/crates/gamelib-launch/tests/runner_real.rs
  - .planning/todos/pending/2026-11-27-runner-result-window-counts-chunks-not-bytes.md
  - .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md
  - .planning/todos/pending/2026-11-29-spawn-async-and-wine-command-results-count-chunks-not-bytes.md
files_deleted:
  - .planning/todos/pending/2026-11-27-runner-result-window-counts-chunks-not-bytes.md
autonomous: true
requirements: ["quick:261129-adt"]

estimate:
  # T1 tracer 45k (golden_runner want-side oracle RED, ByteWindow + unit tests, call_runner adoption + frame test,
  # deltas.json entry, count pin, guard mutation, four cargo runs) + T2 15k (runner_real rewrite + new real-pipe test,
  # doc prose, whole-crate run) + T3 6k (todo move with Resolution, follow-up todo, planning-gates).
  # estimate-calibration: factor 1, 0 samples, confidence low.
  tokens: 66000
  raw_tokens: 66000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "A callRunner result holds the last 512 KiB (524,288 bytes) of each stream exactly as the child wrote it. It starts at the first UTF-8 character boundary at or after that offset. The same output gives the same result however the pipe cut it into reads."
    - "A run that writes more than 50 reads but less than the cap keeps every line. The recorded runner-transcript-legendary-install-progress case (60 reads, 4,878 bytes) now answers all 60 progress lines, and its error-handler text holds all 60 too."
    - "No separator is inserted where one read ends and the next begins, so stderr answers the stream as written, the same as stdout. The one trim that 261129-adr applies to each joined stream is kept as adr landed it."
    - "Two full windows of control bytes (each serialised as six JSON characters) still fit in one reply under the sidecar's 10 MiB line cap. A unit test proves this, and also proves that the old 50 x 64 KiB worst case did not fit."
    - "golden_runner passes with a `result-window-bytes` delta in deltas.json. A test pins how many recorded strings it changes. The `chunk-boundaries` delta no longer says the window counts chunks. No recorded golden JSON (expected/, cases.json, MANIFEST.json) is edited."
    - "spawnAsync and the launch runWineCommand keep their 50-chunk window unchanged, and golden_spawn_async and golden_wine_launch still pass. A new pending todo records that they need the same fix."
    - "The todo is in `.planning/todos/completed/` with a `## Resolution (2026-11-29)` section, and `pnpm planning-gates` is 12/12"
  artifacts:
    - path: "src-tauri/crates/gamelib-launch/src/runner/stream.rs"
      provides: "`WINDOW_BYTES` and `ByteWindow` (`new`, `with_cap`, `push`, `text`, `is_empty`), with unit tests for read-boundary independence, the cap, the character-boundary cut, the 2x-cap memory bound and the pinned cap value"
      contains: "pub struct ByteWindow"
    - path: "src-tauri/crates/gamelib-launch/src/runner/call_runner.rs"
      provides: "`Run.stdout`/`Run.stderr` and `chunk_callback` on `ByteWindow`, with the result, the error-handler text and the game path built from `text()`, and the frame-size unit test"
      contains: "ByteWindow"
    - path: "src-tauri/crates/gamelib-launch/tests/golden_runner.rs"
      provides: "the want-side whole-stream derivation, the under-the-cap check over every recorded stream, and the count pin `the_byte_window_delta_changes_the_recorded_results`"
      contains: "the_byte_window_delta_changes_the_recorded_results"
    - path: "src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json"
      provides: "the `result-window-bytes` delta and the amended `chunk-boundaries` text"
      contains: "result-window-bytes"
    - path: "src-tauri/crates/gamelib-launch/tests/runner_real.rs"
      provides: "real-pipe tests: 60 reads kept whole, and a run past the cap keeping exactly its last bytes"
      contains: "a_run_past_the_byte_window_keeps_its_last_bytes_whatever_the_reads"
    - path: ".planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (2026-11-29)"
    - path: ".planning/todos/pending/2026-11-29-spawn-async-and-wine-command-results-count-chunks-not-bytes.md"
      provides: "the follow-up todo for the two other 50-chunk windows"
      contains: "ready: code"
  key_links:
    - from: "call_runner.rs `chunk_callback` (every helper chunk, and the game path's capture-file tail through `chunk_sink`)"
      to: "stream.rs `ByteWindow::push`"
      via: "`lock(window).push(text)` per pipe"
      pattern: "push\\(text\\)"
    - from: "call_runner.rs `Run::settle` and the two error-handler joins in `execute` and `execute_game`"
      to: "`ByteWindow::text`"
      via: "the ExecResult stdout/stderr and the error-handler text"
      pattern: "\\.text\\(\\)"
    - from: "ExecResult serialised by `launch_runner_call` (lib.rs)"
      to: "the sidecar's stdin reader (`MAX_LINE_LENGTH` 10 MiB in src/backend/sidecar/sidecarRpc.ts)"
      via: "one rustInvoke reply line on the unbounded `launch_runner_call` channel"
      pattern: "MAX_LINE_LENGTH"
    - from: "golden_runner.rs want-side derivation (case script chunks)"
      to: "the replay's result.json and calls.json comparisons"
      via: "the whole printed stream per pipe, under the post-adr trim rule"
      pattern: "the_byte_window_delta_changes_the_recorded_results"
---

<objective>
Close the todo `2026-11-27-runner-result-window-counts-chunks-not-bytes.md` (severity minor) by following its own fix.
It asks for three things: a result window counted in bytes, so it does not depend on read boundaries; one deliberate
change recorded in `golden/runner/deltas.json`; and the goldens re-recorded with that change.

Where the code stands at HEAD `d4db04823` (measured while planning):

- The TS file the todo names (`src/backend/commandRunner.ts`, `memoryLog`) was deleted in 88.2-24 (`686537757`). The
  window now lives in Rust as `ChunkWindow` and `WINDOW_CHUNKS = 50` in `src-tauri/crates/gamelib-launch/src/runner/stream.rs`.
  Three runners use it:
  - `call_runner.rs`: the callRunner result, plus the error-handler text, on both the helper path and the game path;
  - `spawn_async.rs`;
  - `wine_command.rs`.
- callRunner's result is `stdout = window.join("")` and `stderr = window.join("\n")`. The error handler gets both
  windows joined with `""`.
- The TS recorders were deleted too (88.2-23/24), so "re-record the goldens" cannot mean running Node again. The house
  precedent (quick 261127-u6h, 261129-21p, 261129-21r) leaves every recorded JSON as the TS wrote it. The replay derives
  the expected value on the test side, with an oracle that calls no production code, and pins the count it changes.
  This plan follows that precedent.
- Measured over the 93 runner golden cases:
  - Only `runner-transcript-legendary-install-progress` has a pipe with more than 50 chunks: 60 stdout reads,
    4,878 bytes.
  - Two cases have two or more stderr chunks and end on their own:
    `commandRunner--layer-2-callrunner-characterization-66-1-mh-4-layer-2-joins-trimmed-stdout-chunks-with-and-trimmed-stderr-chunks-with-a-newline`
    and `runner-transcript-gog-download-interleaved` (30 stderr reads).
  - The largest recorded stream is 4,878 bytes.

The decision (the todo's "decide on a window counted in bytes (or in lines)"), chosen by the planner:

- **Bytes, not lines.** A line window still cuts a pretty-printed JSON reply that has many lines, and it is unbounded on
  a single huge line. A byte window is bounded and read-boundary independent.
- **512 KiB per stream (`WINDOW_BYTES = 524_288`).** The result travels back to the sidecar as one JSON line on
  `launch_runner_call`. That channel is in `UNBOUNDED_RUST_CHANNELS` in `src/backend/sidecar/sidecarRpc.ts`, and the
  sidecar drops any line over `MAX_LINE_LENGTH` (10 MiB, in characters). `answerOversizedFrame` answers only an
  `invoke` frame, so an oversized reply would leave the call waiting forever.
  - serde_json writes a control byte as six characters (`\u001b`), so the worst case is 6 characters per byte.
  - Two windows of 512 KiB come to at most 6 MiB plus `fullCommand`, which fits.
  - The old worst case of 50 x 64 KiB reads per stream comes to up to 38.4 MiB, which does not.
  - 512 KiB is the largest power of two that fits with headroom.
  - The callers that parse a reply read small JSON: gog import/info, legendary `info --json`, nile
    `list-updates --json` and nile login.
- **The tail starts at a character boundary.** The cut is the first UTF-8 character boundary at or after
  `len - WINDOW_BYTES`, so a multi-byte character is never split. The window does not snap to a line start, so the
  same text always gives the same window.
- **No per-read separator.** A window that holds the stream itself cannot insert anything between reads, and an inserted
  separator depends on read boundaries, which is the defect this todo removes. If adr left `stderr` joined with `"\n"`,
  this change removes that join, and the delta records it.
- **The scope is callRunner only.** The todo names "the runner result" and the runner `deltas.json`. `spawn_async.rs`
  and `wine_command.rs` keep `ChunkWindow`. They have their own goldens built around the 50-chunk boundary, and
  `wine_command.rs` is being edited by sibling 261129-adu in this batch. Task 3 files a follow-up todo for them, so
  they are recorded and not dropped.

Purpose: what a store CLI reply holds stops depending on where the OS cut the pipe, so Node vs Rust and macOS vs Linux
reads give one answer. A long or bursty run can no longer push the reply past the sidecar's frame cap.

Output:
- `ByteWindow` in `stream.rs`, adopted by `call_runner.rs`;
- unit tests, plus a frame-size test;
- the `result-window-bytes` delta with a pinned count;
- real-pipe tests;
- the todo closed, and a follow-up todo filed.

Ordering: this plan depends on 261129-adr, which edits the same join code (`chunk_callback`, `settle`, the
error-handler joins), the same replay and the same `deltas.json`. Plan against the post-adr shape: chunks pushed raw and
trimmed once on the joined text. Find every symbol by name, not by line.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-11-27-runner-result-window-counts-chunks-not-bytes.md
@.planning/todos/pending/2026-11-27-call-runner-trims-each-chunk-so-a-token-split-across-chunks-loses-its-space.md

After adr lands, its todo is in `.planning/todos/completed/` and its summary is at
`.planning/quick/261129-adr-*/261129-adr-SUMMARY.md`. Read both before Task 1.

Planner hooks applied to this quick item:
- API coverage: no external API in scope, and its probe needs a phase, so it was skipped.
- Assumption-delta: needs a phase number, so it was skipped.
- Schema push: no ORM files are in scope, so it was skipped.
- Security: the `<threat_model>` below is at ASVS level 1, blocking on high.

Repo conventions (`Skill("gamelib-conventions")`):
- Formatter: measured with `npx prettier --file-info`, every path this plan writes is either Rust or prettier-ignored.
  - `stream.rs` and `golden_runner.rs` report `{ "ignored": false, "inferredParser": null }`. Prettier has no parser
    for `.rs`, so `cargo fmt -p gamelib-launch --check` is their formatter gate (exit 0 at HEAD).
  - `golden/runner/deltas.json`, the golden `expected/` tree and every `.planning/**` path report
    `{ "ignored": true, "inferredParser": null }`.
  - No task carries a prettier check, because it would be a green that proves nothing.
- Rust shutdown contract: no spawn, task, timer or exit work is added. The window is plain data owned by the run.
- Spawns in tests: `runner_real.rs` already runs every child on a fresh `FakeHome` (the isolated half of the two-profile
  rule). The new real test does the same and adds no real-profile arm, because a byte window does not depend on the
  profile.
- This is Windows; CI is windows, macOS and ubuntu (`rust-test.yml` matrix). `runner_real.rs` is `#![cfg(unix)]`, so
  it compiles to zero tests here and really runs on the macOS and ubuntu legs. The clippy ratchet (equality ceilings)
  runs on the windows and macOS legs. A new warning in cfg(unix) code can only be seen by the macOS leg.

<interfaces>
Symbols at HEAD d4db04823. After adr lands, find them again by symbol name, not by line.

From src-tauri/crates/gamelib-launch/src/runner/stream.rs:
- `pub const WINDOW_CHUNKS: usize = 50;` (~:189)
- `pub struct ChunkWindow { chunks: VecDeque<String> }` (~:194), with `push_raw`, `push_trimmed` (adr may have removed
  this), `join(separator)`, `len` and `is_empty`.
- `use gamelib_log::format::is_js_space;`, the JavaScript `trim` whitespace predicate (U+FEFF yes, U+0085 no).
- The tests module (~:235) holds `the_window_keeps_the_last_fifty_chunks_oldest_first`, which stays for `ChunkWindow`.

From src-tauri/crates/gamelib-launch/src/runner/call_runner.rs:
- `pub const RUNNER_READ_CHUNK: usize = 64 * 1024;` (~:52)
- `pub struct ExecResult { stdout, stderr, full_command, error: Option<String>, abort: Option<bool> }` (~:170), Serialize
  (camelCase `fullCommand`).
- `struct Run { ..., stdout: Arc<Mutex<ChunkWindow>>, stderr: Arc<Mutex<ChunkWindow>> }` (~:435-454).
- `fn chunk_callback(targets, sanitizer, log, output, stdout, stderr) -> ChunkSink` (~:459). The window push is the last
  statement (~:484).
- `execute`: the error-handler text `format!("{}{}", stdout.join(""), stderr.join(""))` (~:579).
- `settle`: `stdout: join("")` and `stderr: join("\n")` (~:606-612).
- `execute_game`: the same error-handler join (~:700).
- The `Run` construction in `call_runner` (~:957-958).
- Tests: `a_gog_token_reaches_the_log_sanitized_while_the_stream_and_the_window_get_it_raw` (~:1403) and
  `a_call_that_names_no_sanitizer_writes_the_chunk_as_it_came` (~:1431) construct windows directly. The ExecResult
  serialisation test is at ~:1460.

From src-tauri/crates/gamelib-launch/tests/golden_runner.rs:
- `let is_game = class_of(&case.call_site) == "game";`. There are 69 `runner.call` (helper) cases and 24
  `runner.call.launch` (game) cases.
- `case.script[i].chunks: Vec<ScriptChunk { stream: "stdout" | "stderr", text }>` (~:129).
- The result.json comparison (~:955-1000). The game arm already derives `want.stdout` from the step's whole printed text
  (`game-merged-streams`).
- The calls.json comparison, with `errorHandler` entries mapped to `["error", text, appName, runner]` (~:1109-1160). The
  `merged` closure strips whitespace for game cases only.
- `fn golden_runner_replays_every_case()` (~:1537) and `fn deltas_json_names_each_delta_with_a_reason()` (~:1603),
  whose list of delta names gains the new one.
- The pinned-count precedent: `the_general_log_delta_reduces_the_recorded_runner_lines` and
  `the_launch_form_delta_rewrites_the_recorded_game_lines`.

From src-tauri/crates/gamelib-launch/tests/runner_real.rs (`#![cfg(unix)]`):
- `Rig::new(prefix)`, `rig.args(script, track, observe)`, `rig.run(args, observer)`, `Observer::stdout_chunks()`.
- `stderr_chunks_join_with_a_newline_and_stdout_chunks_with_nothing` (~:326). adr may have renamed or re-asserted it.
- `a_sixty_chunk_transcript_keeps_the_last_fifty_reads` (~:342).

Sidecar facts (read-only, for the delta text and the frame test comment):
- src/backend/sidecar/sidecarRpc.ts: `const MAX_LINE_LENGTH = 10 * 1024 * 1024`;
  `UNBOUNDED_RUST_CHANNELS` lists `RUST_LAUNCH_RUNNER_CALL`; and `OVERSIZED_INVOKE_HEAD` matches only
  `"kind":"invoke"` frames.

Baselines on this machine at HEAD d4db04823, measured 2026-11-29:
- `cargo test -p gamelib-launch` (whole crate): all binaries ok, 0 failed. `--lib`: 176 passed.
- `--lib runner::stream`: 3 passed. `--lib runner::call_runner`: 21 passed. `--test golden_runner`: 19 passed.
- `cargo +1.99.1 clippy -p gamelib-launch --all-targets`: 0 warnings. `cargo fmt -p gamelib-launch --check`: exit 0.
- `pnpm -s planning-gates`: `12/12 planning gates passed.`
- `rustup` has `1.99.1-x86_64-pc-windows-msvc`.
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: callRunner's result keeps the last 512 KiB of each stream, whatever the reads (window to golden replay)</name>
  <files>src-tauri/crates/gamelib-launch/tests/golden_runner.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/deltas.json, src-tauri/crates/gamelib-launch/src/runner/stream.rs, src-tauri/crates/gamelib-launch/src/runner/call_runner.rs</files>
  <precondition>261129-adr has landed: its commits are on main and its todo is in `.planning/todos/completed/`. `cd src-tauri && cargo test -p gamelib-launch --lib runner:: && cargo test -p gamelib-launch --test golden_runner` passes before any edit. Record the counts it prints as this task's baselines, because adr may have moved them from the 3 + 21 and 19 measured at planning.</precondition>
  <behavior>
    - `ByteWindow` unit tests in stream.rs:
      - Read-boundary independence. One fixed text that mixes ASCII, `é` and a 4-byte emoji, about three times a small
        cap long, is pushed whole, one character at a time, seven characters at a time and line by line into
        `ByteWindow::with_cap(64)`. Every split gives the same `text()`. That text equals the suffix of the full text
        starting at the first character boundary at or after `len - 64`.
      - Under the cap nothing is lost. 60 progress lines of about 80 bytes each, pushed one per chunk into
        `ByteWindow::new()`, give `text()` equal to their concatenation. This is the 60-read regression.
      - A cut inside a character drops the whole character. With `with_cap(5)`, pushing `xé1234` (7 bytes) gives
        `1234`.
      - The memory bound. With `with_cap(16)`, after each of 1,000 pushes of `abc\n` and after one 100-byte push, the
        retained buffer is at most 32 bytes, and `text()` is at most 16 bytes and is the stream's tail.
      - An empty push changes nothing, and a new window is empty.
      - The cap is pinned: `WINDOW_BYTES == 524_288`.
    - call_runner.rs frame test: an `ExecResult` with `stdout` and `stderr` each `"\u{1b}".repeat(WINDOW_BYTES)` and a
      4 KiB `fullCommand` serialises with serde_json to under `10 * 1024 * 1024` bytes. The same result with each stream
      at `50 * RUNNER_READ_CHUNK` ESC bytes serialises to more than that. The comment names `MAX_LINE_LENGTH` in
      sidecarRpc.ts and the unbounded channel.
    - The existing call_runner unit tests pass on `ByteWindow`. The sanitizer-order test asserts `text()` equals the raw
      chunk.
    - golden_runner:
      - Every helper success result's stdout and stderr, and every error-handler text built from the windows, is
        compared against the WANT that the post-adr rule makes of the step's whole printed stream per pipe. It is no
        longer the last 50 chunks, and no per-read separator is inserted.
      - Every recorded stream of every case is checked to be under 512 KiB, and a failure names the case.
      - A count test pins how many recorded strings this delta changes. Planning expects 2: the result stdout and the
        error-handler text of `runner-transcript-legendary-install-progress`. It expects 4 if adr left a `"\n"` stderr
        separator, adding the result stderr of the layer-2 joins case and of `runner-transcript-gog-download-interleaved`.
    - RED: at the pre-change window, the replay with the new WANT fails, naming
      `runner-transcript-legendary-install-progress`.
  </behavior>
  <action>
    Read adr's landed change first. Read its SUMMARY, `git log -3 -p` over `call_runner.rs`, `golden_runner.rs` and
    `deltas.json`, and its new delta key, then note in the SUMMARY:
    - (a) the exact trim adr applies to the joined stdout and stderr, and to the error-handler text, if any; call it the
      post-adr trim rule T;
    - (b) whether stderr is still joined with `"\n"`;
    - (c) how adr's replay builds the WANT for helper success results and error-handler texts: shape A, derived from the
      case script; or shape B, compared against the recorded JSON (possibly re-trimmed).

    RED first, in golden_runner.rs (per the todo's "re-record the goldens with it", done the house way: no recorded JSON
    is edited):
    - Add a test-side helper `printed_stream(step, pipe) -> String`: the step's chunk texts on that pipe, concatenated in
      order. It calls no `gamelib_launch` function.
    - In shape A, change adr's derivation so that it takes every chunk of the step. Remove any last-50 selection and any
      per-read separator, and keep T.
    - In shape B, add a WANT-side override for the strings the byte window changes: every step where a pipe carries more
      than 50 chunks and, if (b) holds, every success step with two or more stderr chunks. For those, set the result
      stdout/stderr and the error-handler text to T applied to the whole printed stream. Assert that the override fires
      only on non-concurrent cases with one result per script step, so a future case that does not fit fails by name.
    - In both shapes, add a check over every case step and pipe that `printed_stream` is under `512 * 1024` bytes. Use
      a test-local literal, not the production constant, and make the panic message name the case and say the oracle
      must take the tail once a case crosses the cap.
    - Add `#[test] fn the_byte_window_delta_changes_the_recorded_results` in the shape of
      `the_launch_form_delta_rewrites_the_recorded_game_lines`. Over all helper cases it counts the compared strings
      (success stdout, success stderr, error-handler text) where the chunk-window form differs from the byte-window
      form. The chunk-window form is the last 50 chunks per pipe with adr's separator. The byte-window form is the whole
      stream. Both forms go through T. Pin the count in `const BYTE_WINDOW_RESULT_STRINGS: usize`, and make the assert
      message list the case ids.
      - Planning expects 2, or 4 if (b) holds. If the measured number is neither, stop and explain it in the SUMMARY
        before pinning.
    - Add `"result-window-bytes"` to the list in `deltas_json_names_each_delta_with_a_reason`.
    - Run `cargo test -p gamelib-launch --test golden_runner` at the unchanged window. It must fail naming
      `runner-transcript-legendary-install-progress`. Keep the failure text for the SUMMARY. That run is the RED.

    GREEN in stream.rs:
    - Add `pub const WINDOW_BYTES: usize = 512 * 1024;`. Its doc comment gives the frame-cap reason from the objective
      in one or two sentences.
    - Add `#[derive(Debug)] pub struct ByteWindow { buf: String, cap: usize }` with `Default`, plus:
      - `pub fn new()`: cap `WINDOW_BYTES`;
      - `pub fn with_cap(cap: usize)`: `cap.max(1)`, for tests;
      - `pub fn push(&mut self, chunk: &str)`: append, and once `buf.len() > 2 * cap`, drain the front up to the tail
        start, so memory stays at most 2 x cap and the drain is amortised (draining on every push would move up to
        512 KiB per chunk on a long install);
      - a private `fn tail_start(&self) -> usize`: `buf.len().saturating_sub(cap)`, advanced to the next
        `is_char_boundary`;
      - `pub fn text(&self) -> &str`: `&buf[tail_start..]`;
      - `pub fn is_empty(&self) -> bool`.
    - Write the `<behavior>` unit tests in the existing tests module. The memory-bound test reads `buf` directly, so the
      public API grows no size getter.
    - Reword the module doc (line 3) to say the callRunner result keeps a byte window, and spawnAsync and runWineCommand
      still keep the 50-chunk one. Reword `ChunkWindow`'s doc comment the same way and point it at the follow-up todo
      filename from Task 3. Keep `ChunkWindow` and `WINDOW_CHUNKS` unchanged for those two runners.

    GREEN in call_runner.rs:
    - `Run.stdout`/`Run.stderr`, `chunk_callback`'s two parameters, the `Run` construction in `call_runner` and the two
      unit tests that build windows all move to `Arc<Mutex<ByteWindow>>`. `chunk_callback` ends with
      `lock(window).push(text)`.
    - `settle`'s stdout and stderr, and the error-handler text in `execute` and in `execute_game`, are built from
      `text()`, with T kept exactly as adr wrote it. stderr gets no separator, the same as stdout.
    - Update the import list from `super::stream`. Reword:
      - the module doc line 4 ("a result built from the last 50 chunks") to name the last `WINDOW_BYTES` of each stream;
      - the comment above `spec.max_buffer = 0` ("built from the chunk windows");
      - `chunk_callback`'s and `execute_game`'s doc mentions of "the window".
    - Add the frame test from `<behavior>` as `two_full_windows_of_control_bytes_fit_one_sidecar_reply`.

    GREEN in deltas.json (one line per key, as the file is written):
    - Add `"result-window-bytes"` after `general-log-launch-form`. Its text covers:
      - the source: quick 261129-adt and the todo runner-result-window-counts-chunks-not-bytes (88.2-07, D-20);
      - what the TS kept: 50 chunks, a chunk being one pipe read of up to 64 KiB;
      - the Rust rule: the last 524,288 bytes of each stream as written, cut forward to a UTF-8 character boundary, with
        no separator between reads, and T unchanged;
      - why 512 KiB: two full windows of control bytes at six JSON characters each fit the sidecar's 10 MiB
        `MAX_LINE_LENGTH`, and an oversized reply on the unbounded `launch_runner_call` channel is dropped unanswered;
      - that no recorded JSON is edited: the replay derives the expected text from the case script on the test side,
        which calls no gamelib_launch function, and checks every recorded stream is under the cap (largest 4,878 bytes);
      - the pinned count, with the case ids;
      - that the game path takes the same window, and `game-merged-streams` is unchanged.
    - Amend the last sentence of `chunk-boundaries`. It currently files the chunk-count quirk as a todo kept as recorded;
      it now says the result window counts bytes since quick 261129-adt (`result-window-bytes`), so a cut no longer
      changes a callRunner result, and spawnAsync and runWineCommand are tracked by the follow-up todo.

    Then:
    - Run the verify commands. Measure the count and pin it.
    - Guard mutation: temporarily set `WINDOW_BYTES` to `4096`. golden_runner must fail naming
      `runner-transcript-legendary-install-progress` (its stdout is 4,878 bytes), and the stream.rs pin test must fail.
      Restore the value and record both failures in the SUMMARY.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-launch --lib runner:: && cargo test -p gamelib-launch --test golden_runner --test golden_spawn_async --test golden_wine_launch   # [EXPECT: all ok; --lib runner:: >= baseline + 7 new; golden_runner = baseline + 1]</automated>
    <automated>out=$(cd src-tauri && cargo test -p gamelib-launch --test golden_runner the_byte_window_delta_changes_the_recorded_results 2>&1) && printf '%s\n' "$out" | grep -c '^test result: ok. 1 passed'   # [EXPECT==1]</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-launch --check && out=$(cargo +1.99.1 clippy -p gamelib-launch --all-targets --message-format=short 2>&1) && test "$(printf '%s\n' "$out" | grep -cE '(^|: )(warning|error)(\[|:)')" = 0   # [HEAD=0 warnings, EXPECT 0]. The .rs paths have no prettier parser and deltas.json is prettier-ignored (measured), so no prettier check is carried</automated>
    <automated>out=$(git status --porcelain -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/expected src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/cases.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/MANIFEST.json) && printf '%s' "$out" | grep -c .   # no recorded golden edited [EXPECT==0]</automated>
  </verify>
  <done>
    - A callRunner result holds the last 512 KiB of each stream as written, independent of read boundaries. Unit tests
      prove the splits, the cap, the character cut, the 2x memory bound and the pinned value.
    - The frame test shows two full windows fit one sidecar reply and the old worst case did not.
    - golden_runner passes with the `result-window-bytes` delta, the under-the-cap check and the pinned count. The
      recorded goldens are untouched, and golden_spawn_async and golden_wine_launch are unchanged and green.
    - The RED and guard-mutation failure texts are recorded for the SUMMARY.
    - One commit holds this task.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Real pipes give the same answer: 60 reads kept whole, a run past the cap keeps exactly its last bytes</name>
  <files>src-tauri/crates/gamelib-launch/tests/runner_real.rs, src-tauri/crates/gamelib-launch/src/runner/mod.rs</files>
  <behavior>
    - `a_sixty_read_transcript_keeps_every_line_whatever_the_reads` replaces
      `a_sixty_chunk_transcript_keeps_the_last_fifty_reads`. It uses the same 60-line `/bin/sh` script with
      `sleep 0.05` between lines. The result's stdout equals T applied to `line1\n...line60\n`, so it holds `line1`
      through `line60`. It also equals T applied to the observer's chunks concatenated, whatever number of reads the
      observer saw.
    - New `a_run_past_the_byte_window_keeps_its_last_bytes_whatever_the_reads`:
      - The script is `i=0; while [ $i -lt 7000 ]; do printf '%080d\n' $i; i=$((i+1)); done`, which writes 567,000
        bytes in many writes.
      - The observer's concatenated stdout is 567,000 bytes.
      - The result's stdout equals T applied to its last `WINDOW_BYTES` bytes, which is ASCII, so the cut is a plain
        offset.
      - The result ends with line 6999 printed as `%080d`, and does not contain 80 consecutive zeros (line 0 left the
        window).
      - `error` is `None`.
    - The stderr real test (adr's name, or `stderr_chunks_join_with_a_newline_and_stdout_chunks_with_nothing` if adr
      kept it) asserts each stream answers the text as written under T: stderr `e1\ne2` and stdout `o1\no2`. If its
      name still claims a newline join, rename it to `each_stream_answers_its_text_as_written`.
  </behavior>
  <action>
    In runner_real.rs:
    - Update the module doc line 3 ("a 60-read transcript keeping the last 50") to name the two byte-window tests.
    - Rewrite and add the tests as `<behavior>` gives them, on the existing `Rig`/`Observer` helpers, each on its own
      fresh `FakeHome` (`Rig::new` with a distinct prefix, such as `runner-real-window-bytes-`). Import `WINDOW_BYTES`
      from `gamelib_launch::runner::stream`. Its value is pinned by Task 1's unit test, so the real test checks only
      that real reads do not change the answer.
    - Apply T exactly as call_runner applies it. If T is the JavaScript trim, use `trim_matches` with
      `gamelib_log::format::is_js_space` if that path is reachable from this test crate, or `str::trim` (the texts here
      are ASCII).
    - Keep the code clippy-plain, because only the macOS leg lints cfg(unix) code: inline format args (`{i:080}`), no
      needless borrows, and no `format!` inside `push_str`.

    In runner/mod.rs, reword the module doc's "[`stream`] the log hand-off, the sinks and the chunk window" so it names
    the result windows: the byte window for callRunner, and the chunk window for spawnAsync and runWineCommand.

    The real tests cannot run on this Windows machine (`#![cfg(unix)]`). The build below proves only that nothing else in
    the crate broke. The SUMMARY must say the two real tests run on the macOS and ubuntu CI legs, and name the CI run
    that showed them green, if one ran before the SUMMARY was written.

    Then run `graphify update .` (AST-only, local; graphify-out is gitignored).
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -p gamelib-launch   # whole crate [HEAD: all ok, 0 failed; EXPECT the same]. runner_real compiles to 0 tests on Windows (#![cfg(unix)]); its real run is the macOS and ubuntu CI legs</automated>
    <automated>grep -cE 'fn (a_sixty_read_transcript_keeps_every_line_whatever_the_reads|a_run_past_the_byte_window_keeps_its_last_bytes_whatever_the_reads)\(' src-tauri/crates/gamelib-launch/tests/runner_real.rs   # [HEAD=0 EXPECT==2]</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-launch --check && out=$(cargo +1.99.1 clippy -p gamelib-launch --all-targets --message-format=short 2>&1) && test "$(printf '%s\n' "$out" | grep -cE '(^|: )(warning|error)(\[|:)')" = 0   # [EXPECT 0]. Both paths are .rs (no prettier parser, measured), so no prettier check is carried</automated>
  </verify>
  <done>
    - runner_real.rs holds the two byte-window real tests and the as-written stderr test, on fresh FakeHomes.
    - The whole crate is green on Windows, and fmt and clippy are clean.
    - mod.rs names the windows correctly.
    - One commit holds this task.
  </done>
</task>

<task type="auto">
  <name>Task 3: Move the todo to completed with a Resolution, and file the follow-up for spawnAsync and runWineCommand</name>
  <files>.planning/todos/pending/2026-11-27-runner-result-window-counts-chunks-not-bytes.md, .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md, .planning/todos/pending/2026-11-29-spawn-async-and-wine-command-results-count-chunks-not-bytes.md</files>
  <action>
    `git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/` with the same filename. Keep its
    frontmatter as written, then append a `## Resolution (2026-11-29)` section in the voice and wrap of
    `.planning/todos/completed/2026-11-25-launch-command-log-line-carries-the-raw-home-path-and-env.md`'s Resolution.
    The section states:
    - **Where the window is now.** `commandRunner.ts` and its `memoryLog` were deleted in 88.2-24 (`686537757`). The
      window was `ChunkWindow` in `gamelib-launch/src/runner/stream.rs`.
    - **The decision.** A byte window, not a line window, with the reason. 512 KiB per stream, with the frame-cap
      arithmetic. The tail starts at a character boundary, and no per-read separator is inserted. Say whether adr had
      left one, from Task 1's note (b).
    - **The goldens.** They were re-derived the house way: the `result-window-bytes` delta, the test-side derivation, the
      under-the-cap check, the pinned count with its case ids, and no recorded JSON edited.
    - **The tests.** The stream.rs unit tests, the frame test, the two real-pipe tests (CI legs), and the RED and
      guard-mutation results from Task 1's SUMMARY notes.
    - **What is unchanged.** spawnAsync and runWineCommand keep the 50-chunk window, and the follow-up todo filename is
      named.
    - **The fix commits, by subject.**
    - **No live-app run was made.**

    Create `.planning/todos/pending/2026-11-29-spawn-async-and-wine-command-results-count-chunks-not-bytes.md`. Copy the
    frontmatter shape of the closed todo, and add the three triage keys by hand, bare and lowercase, in this order after
    `files`: `severity: minor`, `platform: any`, `ready: code`.
    - `created`: now, in ISO form.
    - `title`: "spawnAsync and the launch runWineCommand still answer the last 50 chunks, not the last bytes".
    - `area`: launch.
    - `files`:
      - `src-tauri/crates/gamelib-launch/src/runner/spawn_async.rs` (ChunkWindow, push_raw);
      - `src-tauri/crates/gamelib-launch/src/runner/wine_command.rs` (the two ChunkWindow fields);
      - `src-tauri/crates/gamelib-launch/src/runner/stream.rs` (ChunkWindow, WINDOW_CHUNKS);
      - `src-tauri/crates/gamelib-launch/tests/fixtures/golden/spawn_async/cases.json` (the 50-chunk boundary cases).
    - `## Problem`:
      - the same read-boundary dependence the runner had;
      - the 50 x 64 KiB worst case per stream, which can serialise past the sidecar's 10 MiB `MAX_LINE_LENGTH`. Before
        writing that `launch_spawn_async` and `launch_wine_command` are unbounded, confirm both are in
        `UNBOUNDED_RUST_CHANNELS`, and say what you found;
      - the spawn_async cases built around the boundary: `spawnAsync--createspawnasync-keeps-only-the-last-50-chunks`,
        `spawn-async-stdout-fifty`, `spawn-async-stdout-fifty-one` and `spawn-async-stderr-over-fifty`.
    - `## Solution`: adopt `ByteWindow` from quick 261129-adt, with one delta each in `golden/spawn_async/deltas.json` and
      `golden/wine_launch/deltas.json`, derived on the test side with pinned counts. Say why it was not done in adt: the
      source todo names the runner result, and sibling 261129-adu was editing wine_command.rs in the same batch.

    Do not edit `.planning/STATE.md` or any other todo. The quick-batch orchestrator owns STATE.
  </action>
  <verify>
    <automated>test ! -e .planning/todos/pending/2026-11-27-runner-result-window-counts-chunks-not-bytes.md && grep -c '^## Resolution (2026-11-29)' .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md   # [HEAD=missing EXPECT==1]</automated>
    <automated>grep -cE '^(severity: minor|platform: any|ready: code)$' .planning/todos/pending/2026-11-29-spawn-async-and-wine-command-results-count-chunks-not-bytes.md   # [HEAD=missing EXPECT==3]</automated>
    <automated>out=$(pnpm -s planning-gates 2>&1) && printf '%s\n' "$out" | grep -c '^12/12 planning gates passed.$'   # [HEAD=1 EXPECT==1]. Every path is under .planning/, which is prettier-ignored (measured), so no prettier check is carried</automated>
  </verify>
  <done>
    - The todo is in completed/ with a Resolution covering the decision, the goldens, the tests and what is unchanged.
    - The follow-up todo is in pending/ with all three triage keys.
    - `pnpm planning-gates` is 12/12.
    - One commit holds the move and the new todo.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| store CLI child output -> runner result | A store CLI's stdout and stderr are untrusted text of any size and any bytes. The result built from them crosses Rust -> sidecar as one JSON line on an unbounded channel. |
| test oracle -> replay verdict | The replay's expected text must come from a derivation independent of the production window, or the replay proves nothing. |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261129-adt-01 | Denial of service | the callRunner reply frame on `launch_runner_call` (sidecarRpc.ts `MAX_LINE_LENGTH`, unbounded channel) | medium | mitigate | Task 1: `WINDOW_BYTES = 512 KiB` per stream bounds the reply at 6 MiB worst case. `two_full_windows_of_control_bytes_fit_one_sidecar_reply` asserts it fits under 10 MiB, and that the old 50 x 64 KiB form did not. |
| T-261129-adt-02 | Denial of service | `ByteWindow` memory over a long install | low | mitigate | The amortised drain keeps the buffer at most 2 x cap (1 MiB per stream), and the memory-bound unit test asserts it after every push. There is no per-push 512 KiB move. |
| T-261129-adt-03 | Information disclosure | the result now keeps up to 512 KiB of output, not about 50 reads | low | accept | The result goes to the calling TS store code in memory, as before, and is not logged. The log writers already got every chunk, through the named sanitizers. A gog/nile auth reply was already in the result in full. |
| T-261129-adt-04 | Tampering | the golden_runner WANT derivation | medium | mitigate | `printed_stream` concatenates the case script and calls no gamelib_launch function. The cap is a test literal, checked against every recorded stream. No recorded golden JSON is edited (git status gate). The guard mutation (`WINDOW_BYTES = 4096`) proves the replay fails when the window changes. |
| T-261129-adt-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or upgraded, and no crate is added. The legitimacy gate has nothing to check. |
</threat_model>

<verification>
- `cargo test -p gamelib-launch` passes (the whole crate, run in Task 2). `--lib runner::`, `--test golden_runner`,
  `--test golden_spawn_async` and `--test golden_wine_launch` each pass, with the new tests in the first two.
- `cargo +1.99.1 clippy -p gamelib-launch --all-targets` gives 0 warnings, and `cargo fmt -p gamelib-launch --check`
  exits 0.
- Nothing changed under the runner golden's `expected/`, `cases.json` or `MANIFEST.json`.
- `runner_real.rs`'s two byte-window tests are green on the macOS and ubuntu CI legs. They cannot run on Windows, and
  the SUMMARY says so.
- `pnpm -s planning-gates` prints `12/12 planning gates passed.`
</verification>

<success_criteria>
- A store CLI reply's result text no longer depends on how the OS cut the pipe. A bursty run keeps everything under
  512 KiB, and a long run keeps exactly its last 512 KiB.
- A callRunner reply can never exceed the sidecar's frame cap.
- The change is one named delta with a pinned count, and the recorded goldens are untouched.
- The todo is closed in `completed/` with a Resolution, and the two remaining chunk windows are tracked by a ready todo.
</success_criteria>

<output>
Create `.planning/quick/261129-adt-fix-the-todo-at-planning-todos-pending-2026-11-27-runner-res/261129-adt-SUMMARY.md`
when done. Record:
- adr's landed shape: (a) T, (b) the stderr separator, (c) shape A or B;
- the RED failure text from Task 1;
- the pinned `BYTE_WINDOW_RESULT_STRINGS` and its case ids;
- the guard-mutation results;
- the precondition baselines measured after adr landed;
- that `runner_real.rs` runs only on the CI unix legs.
</output>
