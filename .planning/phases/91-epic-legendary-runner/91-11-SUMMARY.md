---
phase: 91-epic-legendary-runner
plan: 11
subsystem: testing
tags: [legendary, epic, rust, parsers, argv, progress, classifiers, golden, transcripts, regex]

requires:
  - phase: 91-02
    provides: the gamelib-legendary crate pair, its testing and harness features, the transcript-replaying stub
  - phase: 91-06
    provides: golden/argv (93 cases) and golden/classify (49 cases, grown to 52 by 91-07)
  - phase: 91-07
    provides: golden/progress (55 cases) and the 91-04 dry-run classify cases
provides:
  - "gamelib-legendary/src/command.rs: LegendaryCommand, ParamValue and to_argv, reproducing commandToArgsArray for all 93 recorded cases"
  - "gamelib-legendary/src/parse/progress.rs: ProgressState::on_chunk, ChunkOutcome::{payload, log_line}, Action, match_counts; the chunk-stateful progress parser"
  - "gamelib-legendary/src/parse/classify.rs: classify_status, classify_launch_failure, the markers and caps, OutputCapture"
  - "gamelib-legendary/src/parse/output.rs: import_error_lines/text, egl_sync_failed, is_memory_error, auth_login_failed"
  - "gamelib-legendary/src/parse/js.rs: JS parseFloat, Number, Math.round, number text and the whitespace sets"
  - "gamelib-legendary/src/testing.rs (testing feature): transcript and golden loaders, the four-mode fragmentation with CRLF, an order-preserving reader for a golden's input"
  - "tests/golden_argv.rs (93), golden_progress.rs (55), golden_classify.rs (52), transcripts.rs (44 cases); 13 todos for the copied quirks"
affects: [91-13, 91-14, 91-15, 91-16, 91-17]

actuals:
  tokens: 35000
  tasks: 3
  commits: 3
plan_head_before: 9d055944e3fb76efbf36bf6693b0da52f0b86902
plan_head_after: 60e78cdc215ea731754d09a74fb459ffacf212d3

tech-stack:
  added: []
  patterns:
    - "regex without Unicode tables, every pattern spelling its JS semantics out (`.` is not-a-line-terminator including `\\r`, digits `[0-9]`, `\\S` the JS non-space set), proved by a test that a stray `\\d`, `\\s` or `\\S` fails to compile"
    - "JS number semantics in one module (parse/js.rs): parseFloat prefix rules, Number() whole-text rules, Math.round halves-up with sign of zero, JS number text through the store crate's formatter"
    - "a look-ahead pattern the regex crate cannot express is written as a small scanner with the same answer (the status classifier's account check)"
    - "golden replays carry a count constant equal to the manifest and a planted-mismatch guard that edits an in-memory copy of a case"

key-files:
  created:
    - src-tauri/crates/gamelib-legendary/src/command.rs
    - src-tauri/crates/gamelib-legendary/src/testing.rs
    - src-tauri/crates/gamelib-legendary/src/parse/mod.rs
    - src-tauri/crates/gamelib-legendary/src/parse/js.rs
    - src-tauri/crates/gamelib-legendary/src/parse/progress.rs
    - src-tauri/crates/gamelib-legendary/src/parse/classify.rs
    - src-tauri/crates/gamelib-legendary/src/parse/output.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_argv.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_progress.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_classify.rs
    - src-tauri/crates/gamelib-legendary/tests/transcripts.rs
    - .planning/todos/pending/2026-11-29-legendary-*.md (13 files)
  modified:
    - src-tauri/crates/gamelib-legendary/Cargo.toml
    - src-tauri/crates/gamelib-legendary/src/lib.rs
    - src-tauri/Cargo.lock

key-decisions:
  - "The progress parser's `total_download_size_bytes` is an f64 and NaN stands for the TS `undefined`; ChunkOutcome builds the payload and the log line, the caller owns app name and title"
  - "A golden's `input` is read in file order by `golden_case_input_in_order`, because a `serde_json::Value` object sorts its keys (the `preserve_order` feature is off workspace-wide) and the argv parameters follow the TS object's insertion order"
  - "The dialog texts of `legendaryLaunchFailureDialog` are i18n strings the renderer side owns (91.1); golden/classify's dialog case is replayed for its kind vocabulary only, so all 52 cases count"
  - "The `ERROR:` line collector is a split on JS line terminators, not a regex: `^.*ERROR:.*$` with `gm` matches exactly one whole line per line holding `ERROR:`, and Rust's `$` does not sit before a lone `\\r`"
  - "Two D-20 candidates are not copied as quirks: the `#` comment handling (the Rust lexer is the npm-faithful `wrappers::split`, proved by the golden) and `repair()` passing no `onOutput` (the parser does not decide that; 91-15 does)"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "The argv builder reproduces commandToArgsArray for every recorded case: positional order per subcommand, ordered parameters, falsy values dropped, JS number text, install's --install-tag= then repeated --install-tag, launch options through the npm lexer (open quote is the lexer's error), game arguments after --"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/golden_argv.rs ('golden argv: compared 93 floor 93'; planted mismatches in a word, a dropped word, an input, a swapped parameter order, the error text and an input that stops throwing all fail)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The chunk-stateful progress parser matches the TS at every recorded fragmentation, CRLF and Windows and Linux path rewrite (Pitfall 1): per step the progressUpdate and bus payloads, the log line, the current download size and the pending fields"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/golden_progress.rs ('golden progress: compared 55 floor 55', 1224 steps; planted mismatches in percent, eta, bus channel, log text, download size, pending bytes, a dropped update and the emitted count all fail)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Both classifiers and the bounded capture match golden/classify over the real transcripts, each marker alone, the cap boundary (16,000 characters) and CRLF; the three markers and both caps are pinned"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/golden_classify.rs ('golden classify: compared 52 floor 52'; planted mismatches in an answer, a captured length, an errored flag, a marker pushed past the cap, a status input and a marker string all fail)"
        status: pass
    human_judgment: false
  - id: D4
    description: "SC3: every one of the 44 committed transcripts goes through the progress parser, both classifiers and the one-shot checks at the four fragmentations and CRLF, in process at the recorded boundaries; the pieces the Rust fragment cuts and the payloads emitted equal the TS golden's for the six progress transcripts at five variants each; the classifier verdicts equal the 7 status and 9 launch-failure goldens; every meta.json parserMatchCounts equals the Rust count of all 22 keys"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/transcripts.rs ('transcripts: replayed 44 cases (34 real)'; planted mismatches in a count, a missing label, an edited chunk (counts alone, then with the count fixed so the golden catches it) and a removed marker (counts alone, then with the count fixed so the classify golden catches it) all fail)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Quirks the port copies are filed (D-15) and named in the module comments that copy them"
    verification:
      - kind: unit
        ref: "pnpm planning-gates (12/12 passed; todo-frontmatter-gate reports 90 pending todos in vocabulary)"
        status: pass
    human_judgment: false
  - id: D6
    description: "Real Windows and Linux legendary output is not part of any transcript: the windows and linux progress goldens are macOS captures with rewritten paths"
    verification: []
    human_judgment: true
    rationale: "D-05 leaves real Windows and Linux output to Phase 99; this plan replays what 91-07 recorded"

duration: 1h45min
completed: 2026-11-29
status: complete
---

# Phase 91 Plan 11: The Rust argv builder and output parsers, replayed against the goldens and every real transcript Summary

**A pure-Rust legendary argv builder, a chunk-stateful progress parser, the status and launch-failure classifiers and the one-shot output checks, proved equal to the TypeScript by 93 argv, 55 progress and 52 classify goldens and all 44 captured transcripts at four fragmentations with CRLF**

## Performance

- **Duration:** about 1 h 45 min
- **Tasks:** 3 (the first a tracer)
- **Commits:** 3 task commits (plus this summary and the state commit)
- **Files:** 27 changed in the plan (11 Rust sources and tests, 13 todos, Cargo.toml, Cargo.lock, lib.rs)

## Accomplishments

- `command.rs`: `LegendaryCommand` holds the subcommand, the positional words the TS `switch` pushes (fixed per constructor: `install`, `launch`, `update`, `info`, `sync_saves`, `uninstall`, `repair`, `move_game`, `eos_overlay`, `import`, `plain`), the ordered `params`, `extra_arguments`, `game_arguments` and `sdl_list`. `to_argv()` reproduces the builder; launch options go through `gamelib_launch::builders::wrappers::split` (the npm-faithful lexer), and `grep -cE '^shlex *='` over the crate's Cargo.toml prints 0. T-91-25: the argv is a vector, a launch option cannot become a second option of legendary's own because game arguments sit after `--`.
- `parse/progress.rs`: `ProgressState` holds the five pending fields and `current_download_size` across chunks and across runs; `on_chunk(action, chunk, total_bytes)` applies each regex to the whole chunk, takes the first match of an unfilled field, computes percent with JS `parseFloat`, `Math.round` and number text, and emits only when all five fields are set, then resets them. `ChunkOutcome::payload(app)` is the `GameStatus` object, `log_line(title)` the `Progress for` line. The real install transcript emits 8 updates at `recorded` and `line`, 1 at `whole` and 0 at `split-mid-line` (Pitfall 1, asserted).
- `parse/classify.rs`: `classify_status` (the `"account"` look-ahead pattern is a hand-written scanner, because the regex crate has no look-ahead), `classify_launch_failure`, the three markers, `LEGENDARY_LAUNCH_OUTPUT_CAP = 16_000`, and `OutputCapture`, the bounded capture the cap cases need. `parse/output.rs`: `import_error_lines`/`import_error_text`, `egl_sync_failed`, `is_memory_error`, `auth_login_failed` (with the trailing space, for 91.1).
- `testing.rs`: `load_transcript`, `fragment` (the four TS modes, CRLF), the golden loaders and the order-preserving input reader. The transcripts test asserts the pieces the Rust `fragment` makes are exactly the pieces the TS harness recorded in golden/progress, which is independent proof the two cut alike.
- 13 todos filed in `.planning/todos/pending/`, each named in the module comment of the code that copies it.

## Task Commits

1. **Task 1: Tracer, the progress parser against golden/progress** - `0e591340f` (feat). Tracer gate: the verify command was re-run end to end and passed (55 compared, floor 55), so expansion followed.
2. **Task 2: The argv builder and the classifiers** - `c8b0112b4` (feat)
3. **Task 3: SC3 over every transcript, and the copied quirks filed** - `60e78cdc2` (feat)

**Plan metadata:** the docs commit that carries this file, STATE.md and ROADMAP.md.

## Decisions Made

See `key-decisions` above. The two that later plans touch: the parser's `NaN` total, and `golden_case_input_in_order` for any golden whose input order matters.

## D-20 candidates filed as todos

From 91-07 (progress), all copied as recorded: `legendary-progress-state-carries-over-between-runs`, `legendary-progress-download-size-kept-across-runs`, `legendary-progress-percent-uses-rounded-total-and-is-not-clamped`, `legendary-progress-negative-percent-wedges-the-parser`, `legendary-progress-zero-total-sends-infinity-and-undefined-total-sends-nothing`, `legendary-progress-zero-speed-counts-as-unfilled`, `legendary-progress-first-eta-wins-until-the-next-update`, `legendary-progress-mid-line-split-loses-the-value`.
From 91-06 (argv): `legendary-argv-download-subcommand-has-no-positional`, `legendary-argv-unterminated-quote-in-launch-options-throws`, `legendary-argv-empty-sdl-list-emits-a-bare-install-tag`, `legendary-argv-falsy-parameter-values-are-dropped`.
Found here: `legendary-import-error-lines-are-joined-with-no-separator`.

Not filed, because not copied: 91-06 candidate 3 (npm shlex does not read `#` as a comment: the Rust lexer is the npm-faithful one and golden/argv proves it) and 91-07 candidate 9 (TS `repair()` passes no `onOutput`, so the parser never sees repair output; 91-15 decides whether Rust repair reports progress).

**One finding worth carrying to 91-17.** The negative-percent todo is more than a boundary case. A negative percent drops the update while `bytes` and `eta` keep their first match, so with a total that is smaller than legendary's `Download size:` the parser stays silent for the whole run. Replaying the synthetic `eos-install` capture (Download size 247 MiB) with the capture title's 138.6 MiB total emits nothing at any recorded chunk; with its own size it emits. The EOS install takes its total from a different place than install and update, so 91-17 must hand the parser the matching size.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A golden input's key order is lost by `serde_json::Value`**
- **Found during:** Task 2 (argv replay design)
- **Issue:** the `preserve_order` feature of serde_json is off workspace-wide (`cargo tree -e features`), so a `Value` object sorts its keys, and the argv parameters follow the TS object's insertion order. Turning the feature on for one crate would change JSON key order for every crate built with it.
- **Fix:** `testing::OrderedObject` (a map visitor) and `golden_case_input_in_order` read the case file's `input` in file order; the argv test uses it and a planted case swaps two parameters to prove order matters.
- **Files modified:** `src/testing.rs`, `tests/golden_argv.rs`
- **Committed in:** `c8b0112b4`

**2. [Rule 2 - Missing critical functionality] A shared JS semantics module was not in the plan's file list**
- **Found during:** Task 1
- **Issue:** the progress parser, the argv builder (number text) and the classifier all need JS `parseFloat`, `Number()`, `Math.round`, number text and the whitespace sets; Rust's `str::parse::<f64>` accepts `inf` and `nan` and `Number("")` is 0 in JS, so inlining them in three modules would copy and drift.
- **Fix:** `src/parse/js.rs` with unit tests for each edge (`1.2.3`, `5.`, `.`, `inf`, `0x10`, `-0`, half rounding, `-0` text).
- **Files modified:** `src/parse/js.rs` (new), `src/parse/mod.rs`
- **Committed in:** `0e591340f`

**3. [Rule 2 - Missing critical functionality] The bounded capture the cap cases need**
- **Found during:** Task 2
- **Issue:** golden/classify records `capturedCharacters` and cap-boundary cases, which are about the capture, not the classifier; the launch flow (91-16/17) needs the same capture.
- **Fix:** `classify::OutputCapture` (first `cap` characters, `observed`), tested in `parse/classify.rs` and by the cap-boundary goldens.
- **Committed in:** `c8b0112b4`

**Total deviations:** 3 auto-fixed (1 blocking, 2 missing functionality). **Impact:** none on scope; each is a helper the plan's goldens needed.

## Issues Encountered

- The first transcripts run failed on `eos-install` ("all five progress lines are present but nothing was emitted"). It was my harness default total (the capture title's), not a parser bug; it led to the negative-percent finding above, and the test now derives a transcript's total from its own `Download size:` line when there is no golden.
- Nothing is owed live by this plan. Windows and Linux real output stays Phase 99 (D-05); CI's three-OS legs have not run (D-32b, nothing is pushed).

## Known Stubs

None.

## Threat Flags

None. The plan adds pure parsers and tests; the only new dependency edge is `regex`, already locked at 1.13.1 with no new package (T-91-SC). T-91-26: the `regex` crate is linear time, the hand-written scanners (`has_account_name`, `import_error_lines`) are single passes, and the launch classifier reads at most the 16,000-character capture.

## Next Phase Readiness

- 91-13 to 91-17 build their argv with `LegendaryCommand` and read output through `parse/`. The progress call is `state.on_chunk(Action::Installing, chunk, manifest_download_size_bytes)`; keep one `ProgressState` per game, as the TS keeps one per game instance, and pass NaN for an unknown total.
- 91-17 needs the right total for the EOS overlay install (see the finding above).
- 91.1 moves the sign-in probe and launch dialog onto `classify_status` and `classify_launch_failure`; the dialog texts stay renderer side.

## Self-Check: PASSED

- Files: all 11 Rust sources and tests listed under `key-files` exist, and 13 `2026-11-29-legendary-*.md` todos exist.
- Commits `0e591340f`, `c8b0112b4`, `60e78cdc2` are in `git log 9d055944e..HEAD` (3 commits, equal to `commits: 3`).
- Acceptance: `golden progress: compared 55 floor 55`, `golden argv: compared 93 floor 93`, `golden classify: compared 52 floor 52`, `transcripts: replayed 44 cases (34 real)`, each count equal to its manifest; `grep -cE '^shlex *='` over the crate Cargo.toml prints 0.
- Plan verification: `cargo test -p gamelib-legendary --features testing` passes (25 unit, 2 + 2 + 3 + 3 integration tests plus the existing scaffold and flow tests); `cargo clippy -p gamelib-legendary --all-targets --features testing -- -D warnings` and `cargo fmt --check -p gamelib-legendary` are clean; `pnpm planning-gates` 12/12.

---
*Phase: 91-epic-legendary-runner*
*Completed: 2026-11-29*
