---
phase: quick-261204-nne
plan: 01
type: execute
wave: 1 # no file overlap with any sibling in batch 261204-nnd: nnf is gamelib-steamlib, nng gamelib-shortcuts, nnh gamelib-steamsvc. None touches gamelib-launch, its goldens or its test counts
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs
  - src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json
  - .planning/todos/pending/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md
  - .planning/todos/completed/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md
  - .planning/todos/pending/2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines.md
files_deleted:
  - .planning/todos/pending/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md
autonomous: true
requirements:
  - "quick:261204-nne"

estimate:
  tokens: 50000
  raw_tokens: 50000
  tasks: 3
  confidence: low # estimate-calibration: factor 1, 0 samples

must_haves:
  truths:
    - "A gog or nile sanitized chunk that parses whole as one JSON value is answered exactly as before. The whole-chunk parse runs first: an object or array is redacted at any depth and printed as `JSON.stringify` prints it plus one LF, and a top-level primitive comes back as it came. A pretty-printed reply (one object over several lines) still redacts"
    - "A chunk that does not parse whole is answered line by line. It is split after each LF, and each line goes through the same one-value rule. A line that is one JSON object or array is redacted at any depth and printed as `JSON.stringify` plus one LF; a CR before its LF is JSON whitespace and goes. Every other line (text, blank, a primitive, a fragment) comes back byte for byte with its own line end. A last line with no LF that parses gains one LF, as a whole chunk does; one that does not parse stays as it came, with no LF added"
    - "A chunk with no line that parses (non-JSON text, empty, whitespace only, a truncated object, a multi-line fragment) comes back byte for byte, as before. The 8 recorded sanitize vectors of that kind still compare as recorded"
    - "`golden/redaction/vectors.json` and `MANIFEST.json` are byte-identical to `8e09aaf01`. `deltas.json` gains exactly one key, `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value`, appended last, whose reason opens with `quick 261204-nne:`. The four existing reasons are byte-identical. The replay compares the two `two-objects-in-one-chunk` vectors with test-side literals, the 18 of the l6v delta as before, and the other 68 as recorded (88, floor 88). The serde_json oracle checks a chunk that does not parse whole line by line"
    - "No TypeScript changes. gog's and nile's `authLogSanitizer` were deleted in 88.2-24 (`686537757`), the TS only names the sanitizer (`'gogAuth' | 'nileAuth'`), and `authLogSanitizer` is a forbidden identifier in `launchPortComplete.test.ts`. So there is no TS twin to keep in parity"
    - "The todo is in `.planning/todos/completed/`, moved by `git mv`, with a `## Resolution (quick 261204-nne, <date>)` section. The facets line-by-line cannot reach (a token object cut across two reads, and an object spread over several lines in a chunk that does not parse whole) are filed as a new pending todo carrying all three triage keys"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/runner/sanitize.rs
      provides: "the line-by-line fallback in `apply` behind the whole-chunk parse, the rewritten docs, the renamed no-line-parses test, and the line-by-line and whole-first tests"
      contains: "a_chunk_that_is_not_one_value_is_sanitized_line_by_line"
    - path: src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
      provides: "`LINE_BY_LINE_DELTA`, `LINE_BY_LINE_DELTA_VECTORS` (2 literals), the five-key deltas check, the 14-unchanged count, the line-by-line arm of the oracle, and the new delta test"
      contains: "auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json
      provides: "the recorded delta and its reason"
      contains: "quick 261204-nne:"
    - path: .planning/todos/completed/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (quick 261204-nne"
    - path: .planning/todos/pending/2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines.md
      provides: "the residual, filed with severity, platform and ready"
      contains: "ready: code"
  key_links:
    - from: src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
      to: src-tauri/crates/gamelib-launch/src/runner/sanitize.rs
      via: "chunk_callback calls `sanitizer.apply(text)` on each read chunk bound for the log writers. The call site does not change and inherits the fallback"
      pattern: "sanitizer\\.apply\\("
    - from: src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json
      via: "the deltas tests read the file and require the new key with its reason"
      pattern: "deltas.json"
    - from: src-tauri/crates/gamelib-launch/tests/golden_redaction.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/vectors.json
      via: "`wanted_output` answers the two `two-objects-in-one-chunk` vectors from `LINE_BY_LINE_DELTA_VECTORS`; vectors.json stays as the TS recorded it"
      pattern: "LINE_BY_LINE_DELTA_VECTORS"
---

<objective>
Make the gog and nile auth log sanitizers answer a chunk that is not one JSON value line by line, so a token object
beside a preamble line or a second value is redacted instead of written in the clear. Keep the whole-chunk parse first,
so a pretty-printed reply still redacts. Record the change as one delta in `golden/redaction/deltas.json`, close the
todo, and file what line-by-line cannot reach.

**The decision is the item's.** The batch item chose the todo's first option: "fall back to sanitizing it line by line
(keeping the whole-chunk parse first so pretty-printed replies still redact)". The todo's other two options (buffer
chunks in `chunk_callback`; textual redaction of an unparsed line) are not taken. The details below are Claude's
discretion, and the delta reason records them.

**Where the rule lives: Rust only.**
- gog's and nile's `authLogSanitizer` were deleted in 88.2-24 (`686537757`). The TS only names a sanitizer:
  `logSanitizer?: 'gogAuth' | 'nileAuth'` (`src/common/types.ts:557`), the call sites in `gog/user.ts` and
  `nile/user.ts`, and zod `z.enum(['gogAuth', 'nileAuth'])` (`src/common/types/ipc/rustInvoke.ts:1523`).
- `authLogSanitizer` is a forbidden identifier in `src/backend/__tests__/launchPortComplete.test.ts:766`, so no twin
  can come back. No TS replay of `golden/redaction` exists; `golden_redaction.rs` is the only one.
- So "parity" means the golden and the Rust agree, and nothing under `src/` changes.

**What the code does today (measured at `8e09aaf01`).**
- `LogSanitizer::apply` (sanitize.rs:61-74) parses the whole chunk. On an object or array it walks, redacts and
  prints `JSON.stringify` plus LF. On a primitive, or on text that is not one value, it returns the chunk as it came.
- `chunk_callback` (call_runner.rs:502-529) calls `sanitizer.apply(text)` per read chunk (up to `RUNNER_READ_CHUNK`,
  64 KiB), for the log writers only.
- Of the 34 sanitize vectors, 24 parse whole as an object or array and 10 are handed back. Two of the 10 are
  `sanitize-gog-two-objects-in-one-chunk` (input two lines, each one token object, written in the clear) and
  `sanitize-nile-two-objects-in-one-chunk`. The other 8 have no line that parses: `non-json-line`, `empty-line`,
  `whitespace-only-line` and `truncated-json`, for gog and for nile.
- Start counts: lib `runner::` 88 passed, `runner::sanitize` 16, `golden_redaction` 17, `golden_runner` 29, and the
  whole crate 26 binaries, 434 passed, 0 failed. clippy 1.99.1 `-D warnings` and `cargo fmt --check` exit 0.
  `pnpm -s planning-gates` 12/12.
- `golden_runner` names no product sanitizer. Its one sanitizer case is the test-local `mask-secret`, so it is
  unaffected.

**The rule (Claude's discretion within the item's choice).**
- **Whole first.** Parse the whole chunk. If it is one JSON value, answer exactly as today (object or array: redact,
  print, LF; primitive: as it came). Never split a chunk that parses whole.
- **Then line by line.** Otherwise split the chunk after each LF (`str::split_inclusive('\n')`, so each line keeps its
  own LF and the last line may have none). Answer each line with the same one-value rule, and join the answers in
  order.
  - A line that is one object or array: redacted at any depth, printed as `JSON.stringify` plus one LF. A CR before
    the LF is JSON whitespace and goes, as it does for a whole chunk.
  - A line that is a primitive or is not one value: comes back byte for byte, its own line end included.
  - A last line with no LF that parses gains one LF, as a whole chunk with no LF does today. One that does not parse
    stays as it came.
- **Split at LF only.** gogdl and nile are Python and print LF, or CRLF on Windows; the CR of a CRLF is absorbed as
  JSON whitespace. A lone CR is not a separator.
- **Not reached, and filed.** A token object cut across two reads leaves neither read parseable. An object spread over
  several lines, in a chunk that does not parse whole (a pretty-printed reply after a preamble line), has no single
  line that parses. Both are still written as they came, as before this item, so there is no regression. Neither is
  live: gogdl and nile print one flat object to stdout, a pipe separate from stderr. Task 3 files them as
  `2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines`.

Output: the fallback and its tests in sanitize.rs, the recorded delta and its replay, the closed todo, and the residual
todo.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md
@.planning/quick/261204-l6v-fix-todo-planning-todos-pending-2026-11-27-auth-log-sanitize/261204-l6v-SUMMARY.md
@src-tauri/crates/gamelib-launch/src/runner/sanitize.rs
@src-tauri/crates/gamelib-launch/tests/golden_redaction.rs

- `src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json`: four keys, each value one long line,
  laid out as Python `json.dumps(d, indent=2, ensure_ascii=False)` plus LF (measured). Read the
  `auth-sanitizers-redact-at-any-depth-and-add-no-key` reason for the house prose shape.
- `src-tauri/crates/gamelib-launch/src/runner/call_runner.rs` lines 498-529 (`chunk_callback`), read only. It does not
  change.
- Skill("gamelib-conventions"): the `<verify>` formatter section and the todo triage section.
- Machine notes: in this repo `git checkout -- <file>` fires the husky post-checkout hook, which runs `pnpm install`.
  Restore a guard-mutated file from a scratch copy, or with `git show HEAD:<path> > <path>`. Commit with explicit
  pathspecs only: the tree holds two user-modified files (`gamelib-steamlib/tests/boot_bounds.rs` and
  `steamLoginPollLifecycle.test.tsx`) that must not ride along.
- Security: `<threat_model>` below, ASVS L1, block on high.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A gog or nile chunk that is not one JSON value is sanitized line by line, recorded as a golden delta</name>
  <files>src-tauri/crates/gamelib-launch/src/runner/sanitize.rs, src-tauri/crates/gamelib-launch/tests/golden_redaction.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json</files>
  <precondition>On the tree as dispatched, `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib runner::` and `--test golden_redaction --test golden_runner` report 0 failed. Record the passed counts as this task's start (88 / 17 / 29 at `8e09aaf01`). If the start is red, RED and GREEN prove nothing, so stop and report.</precondition>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs, all of it (633 lines): `apply` (53-74), the module doc (1-22), and the tests (443-633).
    - src-tauri/crates/gamelib-launch/tests/golden_redaction.rs, all of it (698 lines): the module doc (27-32), `SANITIZER_DELTA_VECTORS` (58-128), `wanted_output` (234-264), `golden_redaction_replays_every_vector` (347-384), `the_redaction_deltas_file_records_the_decisions` (441-478), `the_sanitizer_delta_is_recorded_and_changes_exactly_the_pinned_vectors` (524-575) and the oracle (577-698).
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json: the `auth-sanitizers-redact-at-any-depth-and-add-no-key` reason.
  </read_first>
  <behavior>
    - Gog, `{"access_token":"a1-synth"}` LF `{"session_id":"s1-synth","x":1}` LF: each line is redacted and re-printed, giving `{"access_token":"<redacted>"}` LF `{"session_id":"<redacted>","x":1}` LF.
    - Gog, `Logging in...` LF `{"refresh_token":"r1-synth","nested":{"user_id":7}}` LF: the preamble comes back byte for byte, and the object line is redacted at any depth, giving `Logging in...` LF `{"refresh_token":"<redacted>","nested":{"user_id":"<redacted>"}}` LF.
    - Gog, `{"access_token":"a2-synth"}` LF `done`: an unparsed last line keeps having no LF, giving `{"access_token":"<redacted>"}` LF `done`.
    - Gog, `Starting` LF `{"access_token":"a3-synth"}` (no final LF): a parsed last line gains one LF, giving `Starting` LF `{"access_token":"<redacted>"}` LF.
    - Gog, `{"access_token":"a4-synth"}` CR LF `ok` CR LF: the parsed line's CR goes and the unparsed line keeps its CRLF, giving `{"access_token":"<redacted>"}` LF `ok` CR LF.
    - Gog, `123` LF `{"user_id":"u1-synth"}` LF LF: a primitive line and a blank line come back as they came, giving `123` LF `{"user_id":"<redacted>"}` LF LF.
    - Nile, `{"url":"u1-synth"}` LF `[{"client_id":"c1-synth"}]` LF gives `{"url":"<redacted>"}` LF `[{"client_id":"<redacted>"}]` LF.
    - Gog, `{"a":1}` LF `{"b":2}` LF gives the same bytes: two token-free values are re-printed line by line. This entry moves here from the does-not-parse test.
    - No answer above holds `synth`.
    - Whole first. A pretty-printed gog reply (`{` LF `  "access_token": "a-synth",` LF `  "x": [1, 2]` LF `}` LF) gives `{"access_token":"<redacted>","x":[1,2]}` LF. Gog `{"access_token":` LF `"b-synth"}` LF gives `{"access_token":"<redacted>"}` LF; split first, neither line would parse and the token would stay in the clear. Nile `[1,` LF `2]` LF gives `[1,2]` LF. Gog `123` LF comes back as `123` LF.
    - A chunk with no line that parses comes back byte for byte. This covers the nine single-line entries of today's does-not-parse test, plus `line one` LF `line two` LF, LF LF, `{` LF `"a":1,` LF, `not json` CR LF `still not` CR LF, and `Traceback (most recent call last):` LF `  File "x", line 1` with no final LF.
    - Golden: `sanitize-gog-two-objects-in-one-chunk` answers `{"access_token":"<redacted>"}` LF `{"session_id":"<redacted>"}` LF. `sanitize-nile-two-objects-in-one-chunk` answers `{"url":"<redacted>"}` LF `{"code_verifier":"<redacted>"}` LF. Every other vector answers as it does at `8e09aaf01`.
  </behavior>
  <action>
    Work RED first, then GREEN, and commit once at the end (the replay is red the moment the product changes, so the
    product, the tests and the delta land together).

    **RED, sanitize.rs tests (per the item's line-by-line decision).**
    - Rename `a_line_that_does_not_parse_comes_back_as_it_was` to `a_chunk_with_no_line_that_parses_comes_back_as_it_was`.
      Remove its two-objects entry (`{"a":1}` LF `{"b":2}` LF), which is now answered line by line. Keep the other
      nine entries and add the five multi-line ones from `<behavior>`. Keep the assertion: output equals input.
    - Add `a_chunk_that_is_not_one_value_is_sanitized_line_by_line`: a table of (sanitizer, chunk, answer) for the
      eight line-by-line cases in `<behavior>`, asserting each answer exactly, and asserting that no answer holds
      `synth`.
    - Add `a_chunk_that_parses_whole_is_answered_whole_before_any_split`: the four whole-first cases from `<behavior>`,
      asserting each answer exactly. It passes at HEAD; it characterises the order, and Task 2's guard mutation B
      proves it bites.
    - Write the strings with Rust escapes or raw strings, as the neighbouring tests do. Run `--lib runner::sanitize`:
      expect `a_chunk_that_is_not_one_value_is_sanitized_line_by_line` to FAIL and the other 17 to pass. Record that
      in SUMMARY.

    **RED, the golden record.**
    - In `deltas.json`, append one key last, `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value`. Keep the
      layout `json.dumps(d, indent=2, ensure_ascii=False)` plus LF, and leave the four existing reasons byte-identical.
      A `python -I` script that loads, adds the key and dumps that way is the safe route.
    - The reason is one paragraph in the sibling reasons' bold-free prose. It must open `quick 261204-nne: todo
      2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.` and then cover:
      - **The cause.** A chunk that was not one JSON value came back as it came, so a token object with a preamble
        line or a second value beside it was written in the clear. `auth-sanitizers-redact-at-any-depth-and-add-no-key`
        kept that as its Unchanged clause and filed it as its residual.
      - **The decision.** Every rule in the objective's "The rule": whole first; then split after each LF, answering
        each line by the same rule. Write the phrase "line by line" verbatim. Include the CR, last-line and LF-only
        details.
      - **The amendment.** Say this amends that delta's Unchanged clause and its residual, and that its reason stays as
        recorded, as the record of quick 261204-l6v's decision.
      - **The goldens.** vectors.json stays byte-identical. The replay compares 2 of the 34 sanitize vectors with this
        delta's answers, test-side literals in `LINE_BY_LINE_DELTA_VECTORS`: `two-objects-in-one-chunk` for gog and
        for nile, each now two redacted lines. 18 compare under the l6v delta. The other 14 sanitize vectors and the
        54 redact vectors compare as recorded (88, floor 88). The 8 vectors with no line that parses still come back
        as they came. golden/runner is unchanged, because no case there names gogAuth or nileAuth.
      - **The residual.** A token object cut across two reads, and an object spread over several lines in a chunk that
        does not parse whole, are still written as they came. It is not live: gogdl and nile print one flat object to
        stdout, a pipe separate from stderr. Name it as filed as todo
        `2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines`.
      - **The close.** Gog's and nile's authLogSanitizer were deleted in 88.2-24 (686537757), so these vectors are
        never re-recorded and this delta is their record.
      - Name no user path and no home placeholder.

    **RED, golden_redaction.rs.**
    - Add `const LINE_BY_LINE_DELTA: &str` holding the key, with a doc line in the house form ("The delta quick
      261204-nne records in `deltas.json` (a test-side literal, never a production constant)").
    - Add `LINE_BY_LINE_DELTA_VECTORS: [(&str, &str); 2]`, the two vector names with the answers from `<behavior>`'s
      Golden line, as hand-written test-side literals ending in LF. Import no production constant.
    - `wanted_output`: on the sanitize branch, look the name up in `SANITIZER_DELTA_VECTORS` and then in
      `LINE_BY_LINE_DELTA_VECTORS`; a name in neither uses the recorded output. Update its doc comment.
    - `golden_redaction_replays_every_vector`: add a presence loop for `LINE_BY_LINE_DELTA_VECTORS`, as for the other
      two tables.
    - `the_redaction_deltas_file_records_the_decisions`: the sorted key list becomes `LINE_BY_LINE_DELTA`,
      `SANITIZER_DELTA`, `LINE_TERMINATOR_DELTA`, `"powershell-verbatim-literals"`, `REDACTION_DELTA` (Python's
      `sorted` gives that order, measured). Extend the comment to name quick 261204-nne.
    - `the_sanitizer_delta_is_recorded_and_changes_exactly_the_pinned_vectors`: count as unchanged only a sanitize
      vector in neither delta table. Assert 14, keeping the message "sanitize vectors compared as recorded". Leave
      every other assertion of that test alone; the l6v reason is unchanged.
    - The oracle, `every_sanitize_answer_redacts_exactly_the_token_keys_its_input_holds`:
      - Move checks (a)-(d) unchanged into a helper, `oracle_check_answer(name, which, input: &Value, keys, text)`.
      - The whole-value arm calls the helper for each candidate, as before.
      - A whole-line primitive is still handed back.
      - When serde_json cannot parse the whole line, split the input and each candidate with
        `split_inclusive('\n')` and assert the same number of lines. For each pair: when serde_json parses the input
        line as an object or array, run the helper on the candidate line; otherwise assert the candidate line equals
        the input line byte for byte.
      - Count a vector with at least one parsed line as answered line by line, adding its parsed lines to a
        lines-answered total. Count a vector with none as handed back, and also assert the whole text equals the
        line.
      - The closing assertions become: gog parsed 12, nile parsed 12, answered line by line 2, lines answered 4,
        handed back 8.
      - Keep the oracle free of product code: std and serde_json only.
    - Add a module-doc paragraph after the l6v one. It names the delta, the 2 vectors, 18 under l6v, 14 plus 54 as
      recorded, and that the oracle checks an unparsed chunk line by line.
    - Run `--test golden_redaction`. Expect exactly `golden_redaction_replays_every_vector` (naming the two
      `two-objects-in-one-chunk` vectors) and the oracle (on the `answered` candidate) to FAIL. Record that in SUMMARY.

    **GREEN, sanitize.rs `apply` (per the item: whole-chunk parse first, then line by line).**
    - Add a private method `answer_value(&self, text: &str) -> Option<String>`. It returns `None` only when `text` is
      not one JSON value. For a top-level primitive it returns `text` unchanged. For an object or array it runs
      today's redact-and-print path and returns `JSON.stringify` plus LF.
    - `apply` returns `answer_value(chunk)` when that is `Some`. Otherwise it maps `chunk.split_inclusive('\n')`
      through `answer_value(line)`, falls back to the line itself, and collects into one String.
    - Rename `apply`'s parameter to `chunk`. Its signature and return type do not change, and `call_runner.rs` is not
      edited.
    - Rewrite the module doc's sanitizer paragraph (lines 9-14) and `apply`'s doc. State the whole-first rule, the
      line-by-line fallback and its line-end rules, the delta name
      `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value`, and the residual (a token object cut across reads,
      and a multi-line value in a chunk that does not parse whole). The `MAX_DEPTH` doc stays as it is; it holds per
      line.
    - Add no dependency and no new file.

    **Finish.** Run the verify gates, then commit only the three files:
    `git commit -m "fix(quick-261204-nne): the gog and nile auth sanitizers answer a chunk that is not one JSON value line by line" -m "<one line naming the delta>" -- src-tauri/crates/gamelib-launch/src/runner/sanitize.rs src-tauri/crates/gamelib-launch/tests/golden_redaction.rs src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json`.
    End the message with the session's Co-Authored-By trailer.
  </action>
  <verify>
    <automated>r=$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib runner::sanitize 2>&1); printf '%s\n' "$r" | grep -cE 'test runner::sanitize::tests::(a_chunk_that_is_not_one_value_is_sanitized_line_by_line|a_chunk_that_parses_whole_is_answered_whole_before_any_split|a_chunk_with_no_line_that_parses_comes_back_as_it_was) \.\.\. ok'   # the three tests pass [HEAD=0 EXPECT==3 @8e09aaf01]</automated>
    <automated>r=$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib runner::sanitize 2>&1); printf '%s\n' "$r" | grep -cE '^test result: ok\. 18 passed; 0 failed'   # one renamed in place, two added, so no old-named copy can survive [HEAD=0 (16 passed) EXPECT==1 @8e09aaf01]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib runner::   # 0 failed; passed = start + 2 [HEAD=88 EXPECT==90 @8e09aaf01]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_redaction --test golden_runner   # 0 failed; golden_redaction = start (no test added, the replay and the oracle changed); golden_runner = start [HEAD=17+29 EXPECT==17+29 @8e09aaf01]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch   # whole crate, 0 failed in every binary (cfg(unix) arms are skipped on Windows; CI's legs run them) [HEAD=26 binaries 434 passed 0 failed EXPECT==436 passed 0 failed @8e09aaf01]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0 @8e09aaf01]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status; rustfmt is the .rs formatter check [HEAD=0 EXPECT==0 @8e09aaf01]</automated>
    <automated>python -I -c "import json,subprocess,sys;p=sys.argv[1];t=open(p,encoding='utf-8',newline='').read();d=json.loads(t);assert t==json.dumps(d,indent=2,ensure_ascii=False)+'\n','not the sibling layout';h=json.loads(subprocess.run(['git','show','8e09aaf01:'+p],capture_output=True,check=True).stdout.decode('utf-8'));k='auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value';assert list(d)==list(h)+[k],list(d);assert all(d[x]==h[x] for x in h),'an existing reason changed';r=d[k];assert r.startswith('quick 261204-nne: todo 2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.'),r[:60];assert all(s in r for s in ('line by line','2 of the 34','two-objects-in-one-chunk','auth-sanitizers-redact-at-any-depth-and-add-no-key','golden/runner','686537757','2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines')),'a required phrase is missing';assert '<HOME>' not in r;print(len(d))" src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json   # printed key count; compares with the batch base, so it holds before and after the commit [HEAD=error:1 EXPECT==5 @8e09aaf01]</automated>
    <automated>git diff --quiet 8e09aaf01 -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/vectors.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/MANIFEST.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner src-tauri/crates/gamelib-launch/src/runner/call_runner.rs src-tauri/crates/gamelib-launch/Cargo.toml   # exit status: the recorded goldens, the call site and the crate manifest are untouched [HEAD=0 EXPECT==0 @8e09aaf01 GUARD MUTATION: edit one byte of vectors.json]</automated>
    <automated>f=$(git diff-tree --no-commit-id --name-only -r HEAD) && printf '%s\n' "$f" | grep -cvE '^src-tauri/crates/gamelib-launch/(src/runner/sanitize\.rs|tests/golden_redaction\.rs|tests/fixtures/golden/redaction/deltas\.json)$'   # after the commit: paths in it other than the three, so no TS file, no Cargo.lock and neither user-modified file can ride along; git's status is captured first [EXPECT==0]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/runner/sanitize.rs src-tauri/crates/gamelib-launch/tests/golden_redaction.rs src-tauri/crates/gamelib-launch/tests/fixtures/golden/redaction/deltas.json; do npx prettier --file-info "$p" 2>/dev/null | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (measured: both .rs report inferredParser null, deltas.json reports ignored true). So no npx prettier --check is written, and cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @8e09aaf01]</automated>
  </verify>
  <done>
    - A gog or nile chunk that is not one JSON value is answered line by line. A chunk that parses whole is answered
      as before, with the whole-chunk parse first.
    - The three sanitize tests pass, and `runner::sanitize` is 18 passed.
    - `deltas.json` records the delta with its reason, appended last, and the four older reasons are unchanged.
    - The replay compares all 88 vectors at the floor, the two split vectors against test-side literals. The oracle
      checks them line by line.
    - The whole crate is 436 passed, 0 failed, and clippy and fmt are clean.
    - One commit holds exactly the three files.
  </done>
</task>

<task type="auto">
  <name>Task 2: Pin the line-by-line delta to exactly the vectors the rule changes, and prove the guards bite</name>
  <files>src-tauri/crates/gamelib-launch/tests/golden_redaction.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-launch/tests/golden_redaction.rs, `the_sanitizer_delta_is_recorded_and_changes_exactly_the_pinned_vectors` as Task 1 left it (the shape to follow).
  </read_first>
  <action>
    **The test.** Add `the_line_by_line_delta_is_recorded_and_changes_exactly_the_split_vectors` after the l6v delta
    test. It records the item's golden/redaction delta.
    - Read `deltas.json[LINE_BY_LINE_DELTA]`. Assert it starts with `quick 261204-nne:`, holds each of "line by line",
      "2 of the 34", `SANITIZER_DELTA` and the todo slug
      `2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came`, and holds no `<HOME>`.
    - For each (name, answered) in `LINE_BY_LINE_DELTA_VECTORS`, assert:
      - it is listed once, and is not a name in `SANITIZER_DELTA_VECTORS`;
      - it is in vectors.json, of a `sanitize-` kind, and the reason names its suffix after `sanitize-gog-` or
        `sanitize-nile-`;
      - the TS handed it back: the recorded output equals the recorded input line;
      - serde_json cannot parse the input line as one value;
      - `answered` differs from the recorded output, holds no `synth`, and holds as many LF as the input line.
    - Compute the set independently. A sanitize vector belongs when serde_json cannot parse its whole line and at
      least one of its `split_inclusive('\n')` lines parses as an object or array.
      - Assert that this computed set equals the pinned names.
      - Assert the scan saw at least `SANITIZE_VECTORS` (34).
      - Use std and serde_json only, sharing no code with the product.
    - The test passes on first run; its bite is the guard mutations below.

    **Guard mutations.** Before each one, copy the file to the session scratchpad. Apply the mutation once and run
    `--lib runner::sanitize` and `--test golden_redaction`. Record the failing test names in SUMMARY. Then copy the file
    back, not `git checkout` (husky), and confirm `git diff --stat` matches the pre-mutation state. Commit none of them.
    - **A**, in `apply`: return the chunk as it came when the whole parse fails (the old rule). Expect
      `a_chunk_that_is_not_one_value_is_sanitized_line_by_line`, `golden_redaction_replays_every_vector` and the oracle
      to FAIL.
    - **B**, in `apply`: always answer line by line, skipping the whole-chunk parse. Expect
      `a_chunk_that_parses_whole_is_answered_whole_before_any_split` and the replay to FAIL; the replay fails on the
      two `pretty-printed-input` vectors.
    - **C**, in the fallback: leave a last line with no LF as it came even when it parses. Expect
      `a_chunk_that_is_not_one_value_is_sanitized_line_by_line` to FAIL.
    - **D**, in `LINE_BY_LINE_DELTA_VECTORS`: put `a-synth` back in place of the gog answer's first `<redacted>`.
      Expect the new test, the replay and the oracle to FAIL.
    - **E**, in `LINE_BY_LINE_DELTA_VECTORS`: drop the nile entry, setting the array length to 1. Expect the new test
      (the computed set differs) and the replay to FAIL.

    **Commit** only the test file:
    `git commit -m "test(quick-261204-nne): pin the line-by-line delta to exactly the vectors it changes" -- src-tauri/crates/gamelib-launch/tests/golden_redaction.rs`,
    with the session's Co-Authored-By trailer.
  </action>
  <verify>
    <automated>r=$(cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_redaction 2>&1); printf '%s\n' "$r" | grep -cE '^test (the_line_by_line_delta_is_recorded_and_changes_exactly_the_split_vectors|every_sanitize_answer_redacts_exactly_the_token_keys_its_input_holds|golden_redaction_replays_every_vector) \.\.\. ok$'   # the new test, the oracle and the replay pass [HEAD=2 EXPECT==3 @8e09aaf01 GUARD MUTATIONS A-E as in the action, each seen red once and restored]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_redaction --test golden_runner   # 0 failed; golden_redaction = Task 1's count + 1; golden_runner unchanged [HEAD=17+29 EXPECT==18+29 @8e09aaf01]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --lib runner::   # 0 failed, unchanged from Task 1 (every guard mutation restored) [EXPECT==90]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch   # whole crate, 0 failed [HEAD=434 EXPECT==437 passed 0 failed @8e09aaf01]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0 @8e09aaf01]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check   # exit status [HEAD=0 EXPECT==0 @8e09aaf01]</automated>
    <automated>git diff --quiet HEAD -- src-tauri/crates/gamelib-launch/src/runner/sanitize.rs   # exit status after the commit: every guard mutation of sanitize.rs was restored, nothing left in the tree [EXPECT==0]</automated>
    <automated>f=$(git diff-tree --no-commit-id --name-only -r HEAD) && printf '%s\n' "$f" | grep -cvE '^src-tauri/crates/gamelib-launch/tests/golden_redaction\.rs$'   # after the commit: paths other than the test file; git's status is captured first [EXPECT==0]</automated>
    <automated>npx prettier --file-info src-tauri/crates/gamelib-launch/tests/golden_redaction.rs 2>/dev/null | grep -cE '"inferredParser":[[:space:]]*null'   # 1: the one written path is .rs, which prettier has no parser for, so no npx prettier --check is written; cargo fmt above is the formatter check [HEAD=1 EXPECT==1 @8e09aaf01]</automated>
  </verify>
  <done>
    - The new test pins the delta's reason and its two vectors. It proves they are exactly the vectors the rule
      changes, computed independently of the product.
    - Guard mutations A-E were each seen red and restored, and SUMMARY records the failing tests for each.
    - `golden_redaction` is 18 and the whole crate 437 passed, 0 failed.
    - One commit holds only the test file.
  </done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with its Resolution, file the residual, refresh the graph</name>
  <files>.planning/todos/completed/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md, .planning/todos/pending/2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines.md</files>
  <read_first>
    - .planning/todos/pending/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md (27 lines).
    - .planning/todos/completed/2026-11-27-auth-log-sanitizers-leave-nested-tokens-and-add-absent-keys.md, its frontmatter (lines 1-12) and its `## Resolution (quick 261204-l6v, 2026-12-04)` section (from line 27): the shape, bold-lead paragraphs in plain prose.
    - Skill("gamelib-conventions"), the todo triage frontmatter section, before writing the new pending todo.
  </read_first>
  <action>
    **Close the todo.**
    - Run
      `git mv .planning/todos/pending/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md .planning/todos/completed/`.
      Use `git mv`, not a copy and a delete.
    - Leave the frontmatter alone: `completed/` is exempt from the todo gate.
    - Append `## Resolution (quick 261204-nne, <today's date, YYYY-MM-DD>)` in the sibling's bold-lead prose. Cover:
      - **Where it lives.** Only in `LogSanitizer::apply`. The TS twin was deleted in 88.2-24 (`686537757`), so
        nothing under `src/` changed.
      - **Decision.** The todo's first option, chosen by the batch item: the whole-chunk parse first, then line by
        line. Give the line-end rules (CR goes on a parsed line; an unparsed line keeps its own end; a parsed last line
        gains one LF; split at LF only). Say why the other two options were not taken: the item chose this one.
      - **Change.** Name `answer_value` and the fallback in `apply`. Name the renamed
        `a_chunk_with_no_line_that_parses_comes_back_as_it_was` and the two new tests.
      - **Golden.**
        - `golden/redaction/deltas.json` records `auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value`, and
          vectors.json is byte-identical.
        - 2 of the 34 sanitize vectors compare with test-side literals, 18 under the l6v delta, and the other 68 as
          recorded (88, floor 88).
        - The oracle checks an unparsed chunk line by line.
        - `the_line_by_line_delta_is_recorded_and_changes_exactly_the_split_vectors` pins the set.
        - `golden/runner` is unchanged.
      - **Residual.** Name the new pending todo, and say why it is not live.
      - **Verified.** The Windows counts after Task 1 and Task 2, their two commit shas, the RED results, and guard
        mutations A-E seen red.
    - Name no user path.

    **File the residual.** Write
    `.planning/todos/pending/2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines.md`,
    matching the closed todo's frontmatter shape.
    - `created:` an ISO timestamp for today.
    - `title:` "The gog and nile auth sanitizers write a token object cut across two reads, or spread over lines in a
      chunk that does not parse, as it came".
    - `area: launch`.
    - `files:`
      - `src-tauri/crates/gamelib-launch/src/runner/sanitize.rs` (apply answers each line of an unparsed chunk alone);
      - `src-tauri/crates/gamelib-launch/src/runner/call_runner.rs` (`chunk_callback` sanitizes per read chunk, up to
        `RUNNER_READ_CHUNK`).
    - Then, by hand and in this order: `severity: minor`, `platform: any`, `ready: code`. These are bare, lowercase
      and exact (gamelib-conventions: the `/gsd-add-todo` template omits them).
    - `## Problem`. Recorded by quick 261204-nne, which answers a chunk that is not one JSON value line by line. Two
      shapes still reach the log as they came, tokens included, because no single line of them parses:
      - a token object cut across two reads;
      - an object spread over several lines in a chunk that does not parse whole, such as a pretty-printed reply after
        a preamble line.
      It is not live: gogdl and nile print one flat object to stdout, a pipe separate from stderr.
    - `## Solution`. Not decided. Options:
      - buffer a sanitized call's chunks to end of stream in `chunk_callback`, so the whole reply is parsed once;
      - redact token-keyed string values textually in a line that does not parse.
      Record the choice as a `golden/redaction` delta.

    **Finish.**
    - Run `graphify update .` (CLAUDE.md: after modifying code). `graphify-out/` is gitignored, so nothing from it is
      staged.
    - Commit only the rename and the new todo:
      `git commit -m "docs(quick-261204-nne): close the unparsed-chunk sanitizer todo and file the cut-across-reads residual" -m "<one line>" -- .planning/todos/pending/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md .planning/todos/completed/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md .planning/todos/pending/2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines.md`,
      with the session's Co-Authored-By trailer.
    - Leave PLAN, SUMMARY and STATE to the quick-batch workflow's own docs commit.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md && test ! -e .planning/todos/pending/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md   # exit status [HEAD=1 EXPECT==0 @8e09aaf01]</automated>
    <automated>grep -cE '^## Resolution \(quick 261204-nne, 20[0-9]{2}-[0-9]{2}-[0-9]{2}\)$' .planning/todos/completed/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md   # the file is absent at HEAD [HEAD=error:2 EXPECT==1 @8e09aaf01]</automated>
    <automated>grep -c 'auth-sanitizers-line-by-line-when-a-chunk-is-not-one-value\|686537757\|2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines' .planning/todos/completed/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md   # the Resolution names the delta, the TS deletion and the residual todo [HEAD=error:2 EXPECT>=3 @8e09aaf01]</automated>
    <automated>python -I -c "import sys;t=open(sys.argv[1],encoding='utf-8').read();fm=t.split('---')[1].splitlines();k=[l.split(':')[0] for l in fm if l and not l.startswith(' ')];i=k.index('severity');assert k[i:i+3]==['severity','platform','ready'],k;assert 'severity: minor' in fm and 'platform: any' in fm and 'ready: code' in fm;assert '## Problem' in t and '## Solution' in t;print('ok')" .planning/todos/pending/2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines.md   # the three triage keys, bare and in order, plus both sections [HEAD=error:2 EXPECT==ok @8e09aaf01]</automated>
    <automated>s=$(git log -1 --format=%s -- .planning/todos/completed/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came.md) && printf '%s\n' "$s" | grep -c '^docs(quick-261204-nne)'   # the rename is committed; git's status is captured before the grep [HEAD=0 EXPECT==1 @8e09aaf01]</automated>
    <automated>f=$(git diff-tree --no-commit-id --name-only -r HEAD) && printf '%s\n' "$f" | grep -cvE '^\.planning/todos/(pending|completed)/2026-12-04-auth-log-sanitizers-write-a-chunk-that-is-not-one-json-value-as-it-came\.md$|^\.planning/todos/pending/2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines\.md$'   # paths in the commit other than the rename's two sides and the new todo; git's status is captured first [EXPECT==0]</automated>
    <automated>pnpm -s planning-gates   # gates passed of 12; the todo gate reads the new pending todo [HEAD=12 EXPECT==12 @8e09aaf01]</automated>
    Formatter: every path written is under `.planning/` and is prettier-ignored (`{ "ignored": true, "inferredParser": null }`, measured on a `.planning/todos/completed/` path), so no `npx prettier --check` is written. It would be a green that proves nothing.
  </verify>
  <done>
    - The todo is in `.planning/todos/completed/`, moved by `git mv`.
    - Its Resolution records where the rule lives, the decision, the change, the delta, the residual and the counts.
    - The residual is a pending todo with `severity: minor`, `platform: any` and `ready: code`.
    - Only those paths are committed, and the planning gates pass 12 of 12.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| gogdl / nile stdout -> runner and per-game log writers | The auth CLIs print token-exchange objects. `chunk_callback` sends each read chunk through the named sanitizer before any log write |
| GameLib logs -> log upload (`log_upload.rs`, a public paste) | Anything the sanitizer passes reaches a log the user can upload |
| unparsed chunk -> the line-by-line fallback | Untrusted text is split and each line parsed again, under the same depth bound |
| recorded golden -> replay | The 34 recorded sanitize vectors are the only record of the deleted TS behaviour |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-nne-01 | Information Disclosure | `LogSanitizer::apply`: a token object beside a preamble line or a second value in one chunk | medium | mitigate | Task 1's fallback answers each line alone, so a line that is one object or array is redacted at any depth. The line-by-line unit test asserts exact answers and that no `synth` survives. The replay compares both `two-objects-in-one-chunk` vectors with test-side literals, and the oracle checks each parsed line's redaction count and key paths. Guard mutation A is seen red |
| T-nne-02 | Information Disclosure | splitting a chunk that parses whole (a pretty-printed reply) so no line parses and the token stays in the clear | medium | mitigate | The whole-chunk parse stays first (Task 1). `a_chunk_that_parses_whole_is_answered_whole_before_any_split` includes a token whose value sits on its own line. The two `pretty-printed-input` vectors stay in the replay. Guard mutation B is seen red |
| T-nne-03 | Information Disclosure | a token object as the last line of a chunk with no final LF | low | mitigate | The fallback answers the last line like any other and adds one LF when it parses. The unit test has that case, and guard mutation C is seen red |
| T-nne-04 | Information Disclosure | a token object cut across two reads, or an object spread over several lines in a chunk that does not parse whole | low | accept | No line of it parses, so it is written as it came, as before this item: no regression. It is not live, because gogdl and nile print one flat object per auth run to stdout, a pipe separate from stderr. It is named in the delta reason and filed as todo `2026-12-04-auth-log-sanitizers-miss-a-token-object-cut-across-reads-or-spread-over-lines` (Task 3) |
| T-nne-05 | Tampering (log integrity) | non-JSON lines altered by the fallback | low | mitigate | A line that is not one object or array comes back byte for byte with its own line end. The renamed no-line-parses test holds multi-line text, blank lines and CRLF. The oracle asserts every unparsed line byte-equal, and the 8 handed-back vectors compare as recorded |
| T-nne-06 | Denial of Service | an unparsed chunk is parsed a second time, line by line | low | accept | The work is linear in a chunk of at most `RUNNER_READ_CHUNK` (64 KiB). Each line's recursion is bounded by `MAX_DEPTH` (512) as before. No new allocation is unbounded, and no spawn, task or timer is added (the Rust shutdown contract is not engaged) |
| T-nne-07 | Tampering | the recorded redaction golden and the existing delta reasons | medium | mitigate | `vectors.json`, `MANIFEST.json`, `golden/runner`, `call_runner.rs` and the crate's `Cargo.toml` stay byte-identical to `8e09aaf01` (`git diff --quiet` gate). The four existing `deltas.json` reasons are compared with `8e09aaf01` (python gate). The two hand-written literals are checked by the serde_json oracle and by Task 2's independently computed set. Guard mutations D and E are seen red, and the floor stays 88 |
| T-nne-08 | Information Disclosure | TS twin drift | low | mitigate | No twin exists: both functions were deleted in 88.2-24 (`686537757`), and `authLogSanitizer` is a forbidden identifier in `launchPortComplete.test.ts`. The per-commit path gates prove no file under `src/` is committed |
| T-nne-09 | Information Disclosure | a token object after a lone-CR separator | low | accept | The split is at LF only. gogdl and nile are Python and print LF, or CRLF on Windows; the CR of a CRLF is absorbed as JSON whitespace. A lone-CR chunk stays one line and, if it does not parse, comes back as it came, as before |
| T-nne-SC | Tampering | npm/pip/cargo installs | high | mitigate | No package is installed or upgraded. The Task 1 per-commit path gate proves `src-tauri/Cargo.lock` is not in the commit, and the diff gate proves the crate's `Cargo.toml` is untouched (serde_json is already a dependency the test file uses), so the legitimacy gate has nothing to check |
</threat_model>

<verification>
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch`: 0 failed in every binary. That is 434 passed at
  `8e09aaf01`, 436 after Task 1 (+2 sanitize units) and 437 after Task 2 (+1 golden_redaction). No sibling in batch
  261204-nnd touches gamelib-launch.
- `cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings` and
  `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch --check`: exit 0.
- `golden_redaction_replays_every_vector` passes: zero failures over all 88 vectors, at or above the floor of 88.
- `vectors.json`, `MANIFEST.json`, `golden/runner` and `call_runner.rs` are byte-identical to `8e09aaf01`.
  `deltas.json` has 5 keys, and the first four are byte-identical.
- No file under `src/` is in any of the three commits.
- `pnpm -s planning-gates`: 12/12.
</verification>

<success_criteria>
- A gog or nile auth reply that shares its chunk with a preamble line or a second value logs `<redacted>` in place of
  each token, line by line. A reply that is one JSON value, pretty-printed or not, logs exactly as before.
- The change is recorded as one delta in `golden/redaction/deltas.json`. The 2 vectors it changes are pinned by name
  and proven to be exactly the vectors the rule changes, and the oracle checks every answer line by line.
- The todo is closed with a Resolution. The two shapes line-by-line cannot reach (cut across reads, spread over lines)
  are filed as their own triaged todo.
</success_criteria>

<output>
Create `.planning/quick/261204-nne-fix-todo-planning-todos-pending-2026-12-04-auth-log-sanitize/261204-nne-SUMMARY.md` when done
</output>
