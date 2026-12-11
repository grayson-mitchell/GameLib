---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 13
subsystem: rust-port
tags: [rust, gogdl, argv, parsers, golden, transcripts, progress, d-13]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-03 crate layout (command.rs and parse/ empty, testing.rs helpers); 92-06 golden/runner; 92-11 golden/parsers (105 cases) and the corpus floors; 92-05 and 92-07 real transcripts"
provides:
  - "command::{GogdlCommand, LaunchArgv, SaveSyncFlag, Secret, ArgvRefusal}: every gogdl call site's argv"
  - "parse::progress::{parse_gogdl_progress, ResumeBaselines, ProgressState (begin_run, on_chunk, on_pipe_chunk, finish_run), ChunkOutcome}"
  - "parse::output::{json_parse, credentials, login, import_data, install_info, stored_timestamp, launch_command}; parse::js"
  - "tests/parser_deltas/mod.rs (the case lists of four deltas) and golden/parsers/deltas.json (four keys)"
affects: [92-14, 92-15, 92-17, 92-19, 92-21, 92-22, 92-23, 92-24]

actuals:
  tokens: 49200   # chars/4 over the net diff outside .planning (196786 chars, src-tauri only)
  tasks: 3
  # MEASURED: git rev-list --count 88fd2dba59..HEAD is 7 and every one of the seven is a 92-13 commit.
  commits: 7
plan_head_before: 88fd2dba593a800e4dbc282c3af6afb17933196b
plan_head_after: 52c836af0bf4c39bb72dd501ca5b1bf0b82ca315

tech-stack:
  added: []
  patterns:
    - "A delta is a key in deltas.json, a case list in parser_deltas/mod.rs and a doc line in progress.rs; its expectation reads the TS premise out of the golden and the fix out of the trace, and a test holds the case list equal to the cases whose golden shows the premise"
    - "A test-side order-blind argv decoder: the recorded tail is read back by flag name and arity, so only the builder's own order can make the round trip pass"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/parse/js.rs
    - src-tauri/crates/gamelib-gog/src/parse/progress.rs
    - src-tauri/crates/gamelib-gog/src/parse/output.rs
    - src-tauri/crates/gamelib-gog/tests/golden_parsers.rs
    - src-tauri/crates/gamelib-gog/tests/golden_argv.rs
    - src-tauri/crates/gamelib-gog/tests/output_transcripts.rs
    - src-tauri/crates/gamelib-gog/tests/parser_deltas/mod.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/command.rs
    - src-tauri/crates/gamelib-gog/src/parse/mod.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/parsers/deltas.json

key-decisions:
  - "There is no TS builder to port: each call site wrote its commandParts inline, so a GogdlCommand variant is one call site and to_argv reproduces its array"
  - "SaveSyncFlag is the closed set of the four words gogdl reads; the recorded any-arg case (a free string) is named in UNEXPRESSIBLE and shown refused by the decoder, 92-22 closes the op at its boundary"
  - "json_parse is serde_json over JsValue; three differences from V8 (a lone surrogate escape, a number past the f64 range, nesting past 128) are pinned by tests and named in the module doc, none is in any GOG answer"
  - "login accepts a null answer, as the TS did (null?.error is undefined); the fix belongs to the sign-in plans"

patterns-established:
  - "The tracer is pinned at parity in its own commit and re-expressed as 'equal up to the first step a named delta changes' once fixes land"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan ports argv and parsers and does not close it

duration: 215min
completed: 2026-12-12
---

# Phase 92 Plan 13: Rust argv builders and parsers Summary

**Typed gogdl argv builders (`command.rs`) and output parsers (`parse/`) in `gamelib-gog`, replayed against the TS goldens and every real transcript, with four progress-parser quirks fixed in their own commits.**

## What was built

- **Task 1, tracer (`d31b3793bd`).** `parse/js.rs` (copied, one-way rule bars a `gamelib-legendary` dependency, with extra `Number` vectors for `0x`/`0b`/`0o`, `Infinity` and padding), `parse/progress.rs` (`parse_gogdl_progress`, `ResumeBaselines`, `ProgressState::on_chunk`, `ChunkOutcome::{payload, log_line}`) and `tests/golden_parsers.rs`. At this commit the real `install-capture-title` transcript replays all 33 steps equal to the TS golden: every strict read, every held field, 9 updates, log lines and bus emits. The class-shorthand scan reads `src/parse/*.rs` and `src/command.rs` at run time and has a planted-line self-test.
- **Task 2 (`26b3fa53c3`).** `command.rs` (`GogdlCommand`, `to_argv`, `subcommand`, `Secret`, `ArgvRefusal`, `SaveSyncFlag`, `LaunchArgv`), `parse/output.rs`, `tests/golden_argv.rs`, `tests/output_transcripts.rs`.
- **Task 3.** `34900b49d1` replays all 105 `golden/parsers` cases at parity and adds the corpus guards; then four `fix(92-13)` commits, one per `deltas.json` key.

## Compared counts and floors

| Replay | Compared | Floor | Where the floor is held |
| --- | --- | --- | --- |
| `golden/runner` argv | 33 | 33 | `RUNNER_ARGV_FLOOR` equals the MANIFEST floor and count |
| argv sweep (every other family's non-`launch` calls) | 216 (+1 refused, see below) | 216 | `SWEEP_FLOOR`, the measured count |
| `golden/parsers` | 105 | 105 | `PARSERS_FLOOR` equals the MANIFEST floor and count; no MANIFEST moved |
| one-shot parsers over real transcripts | 39 (13 rows x 3 twins) | all of the family | `ROWS` has an entry per `auth`/`import`/`info`/`save-sync`/`launch` transcript |

Also checked: every transcript directory has its `progress--<dir>--recorded` case; every non-inline run holds exactly the pieces its recipe cuts that transcript into (87 runs); each transcript's `parserMatchCounts` equal the Rust pattern counts per pipe; the launch family's 46 `launch` calls lead with the install path and app id; `launch--darwin--launcher-args-and-caller-args` rebuilds its recorded argv from its input through `GogdlCommand::Launch`. Tempdir copies prove the comparisons can fail: two flags swapped, a word added, an emptied `runnerCalls`, a manifest that counts a missing case, a floor of 0, one edited field.

The one sweep call the builder cannot express is `saves/sync--darwin--any-arg` (the TS passed `--skip-upload --anything-at-all` as the save-sync direction). It is named in `UNEXPRESSIBLE` and the test shows the decoder refuses it, so it is not a hole.

## Quirk table

| Quirk | TS line | Fix or owner |
| --- | --- | --- |
| A field cut by a pipe-read boundary matches neither half and is lost | games.ts:342 (`onInstallOrUpdateOutput` reads each piece alone) | `gog-progress-whole-lines`: `on_pipe_chunk` holds each pipe's tail (64 KiB cap), `finish_run` reads the rest. Names 6 cases (the cut boundary case and 5 real `split-mid-line` variants) |
| A read `0.00` percent or speed counts as unfilled and is overwritten by the next chunk | games.ts:354, 387, 395 (`!progress.percent`, `!progress.downSpeed`, `!progress.diskSpeed`) | `gog-progress-zero-is-a-value`: a field is read only while `None` and kept until the update goes out. Names 26 cases |
| First ETA and first Downloaded match win until an update resets them | games.ts:374, 380 | `gog-progress-last-match-wins`: last match of a chunk wins, a later chunk replaces a pending one. Names 27 cases |
| The five pending fields live as long as the game object | games.ts:333, 349, 425 | `gog-progress-fresh-state-per-run`: `begin_run` clears pending fields and tails, baselines stay. Names 1 case (`carry-over--held-fields-across-runs`); the real interrupted/resumed transcripts end their runs with nothing pending |
| The resume baseline is cleared only on the install error paths | games.ts:521, 525 | 92-21 (the sink clears where games.ts:521 did) |
| Percent and the two speeds keep the first match of a chunk; the loose `Progress: <n>.<n> ` and the strict `<done>/<total>` regexes may pick different lines | games.ts:354-370, resumeProgress.ts:8 | Kept at parity: not fired by any gogdl output in the corpus |
| The speed pattern `(\S+.) MiB` takes a blank into its capture on a double space | games.ts:387, 395 | Kept at parity (`boundary--speed-double-space`); `Number` trims it, so the value is unchanged |
| `String(installLanguage)` writes the text `undefined` into `--lang` | games.ts:479 | `--lang undefined` is reproduced when passed (a unit test pins it); 92-21 decides what the install flow hands over |
| `login` accepts a `null` or `[]` answer as a success (`data?.error` of null is undefined) | user.ts:182-183 | 92-15 / 92-17 |
| An import parse failure puts V8's parse error text (a position in the output) into the user-visible message | games.ts:295-298 | `JsonFailure` carries only the length (T-92-63); 92-23 builds its message from it |
| A save-sync stdout is stored as the next timestamp even on failure and even when only white space (`""`) | games.ts:1176-1178 | 92-22 (Pitfall 6 parity in `stored_timestamp`) |
| Any string reaches gogdl as the save-sync direction (quirk (d) of 92-12) | games.ts:1123, 1146-1155 | `SaveSyncFlag` is closed; 92-22 `gog-sync-saves-arg-is-a-closed-set` |
| An empty direction word is pushed and dropped by the runner | games.ts:1146-1155 | `flag: None` writes no word; the drop stays 92-14's |
| `info` passes the branch `'null'` for "none" | library.ts:827, 889 | `InfoArgs::branch` is `Option`; 92-19 maps the sentinel |

## The `ROWS` reasons

| Transcript family (x `--linux`, `--win32`) | Outcome | TS line that decides it |
| --- | --- | --- |
| `auth-cached`, `auth-refresh` | credentials truthy; login accepted | user.ts:374-375 `JSON.parse(stdout)` is a token object and `if (credentials)` caches it; user.ts:182-183 `data?.error` is undefined |
| `auth-expired`, `auth-network-down` | credentials falsy; login accepted | user.ts:374-375 `JSON.parse('null')` is null so nothing is cached; user.ts:183 `null?.error` is undefined |
| `import-scratch-copy` | build-id 56333733286993264, app-name 1769415595 | library.ts:176-185 and games.ts:294, 301 |
| `import-empty-folder` | unparsed, length 0 | library.ts:176 and games.ts:294: gogdl crashed (exit 1), `JSON.parse('')` throws into the catch |
| `info-1542190742-windows`, `info-1769415595-osx`, `info-capture-title` | parsed | library.ts:902 passes, library.ts:945 `JSON.parse` |
| `info-unknown-app` | no output | library.ts:902 `!res.stdout` (exit 1, content-system line on stderr only) |
| `save-sync-download`, `save-sync-upload` | stored `1767225600.000000` | games.ts:1176-1178 |
| `launch-capture-title` | a launch line | no TS line reads it (the parser is new); hits once per `launch-*` transcript and nowhere else |

## Deviations from Plan

**1. [Scope] The tracer is equal to the TS golden only up to the first named delta once the fixes land.**
- **Found during:** Task 3, fix 2.
- **Issue:** `gog-progress-zero-is-a-value` names the tracer case (the golden loses a held zero at step 7), so after it the Rust trace no longer equals the golden everywhere: it emits at step 18 where the TS emitted at 20, with the held 0.00 percent and speeds the TS had replaced. The must-have "equals the TS golden's parsed, held, log and payload" held in full at `d31b3793bd` (33 steps, 9 updates).
- **Fix:** `tracer_real_download_matches_the_ts_golden` now asserts the strict read is equal at every step, the first difference is the step the zero delta's premise first shows (so nothing but a named delta moves it), and an update before it is equal. The planted-mismatch test plants at the first emitting step.
- **Consequence worth knowing:** with the specified fix a percent read as 0.00 stays until the update goes out, so on the real recorded fragmentation the first update after the opening report carries percent 0 with a 57 s ETA. 92-21 or a later plan may want the percent to follow the newest report (as the ETA and bytes now do); the plan specified "kept until the update goes out" and that is what is built.
- **Commits:** 414bcf79f4.

**2. [Rule 3 - Blocking] `ArgvRefusal` converts from `(ArgvSetting, ShlexError)`, not from `ShlexError`.**
- **Issue:** the plan names `From<ShlexError>`, but a refusal names the setting (launch options or launcher arguments) and a bare `ShlexError` does not know which. Legendary had one setting.
- **Fix:** `From<(ArgvSetting, ShlexError)>`; `message()` returns a `String` built from the fixed `ShlexError::problem()` literals.

**3. [Scope] `parse::progress::match_counts` is keyed like the transcript recorder.**
- **Issue:** written first with legendary's keys; the transcripts' `parserMatchCounts` use `percent`, `eta`, `bytes`, `downSpeed`, `diskSpeed`, `progressTotals`.
- **Fix:** renamed in the parity commit; a test holds every transcript to its recorded count.

**4. [Scope] The plan's `<automated>` blocks were run as their parts, not verbatim.**
- The commands (`cargo test`, `cargo clippy -D warnings`, `cargo fmt --check`, the `deltas.json` key check against `progress.rs` and `parser_deltas/mod.rs`, `jest gogFixtureRedaction`, `prettier --file-info` showing `deltas.json` ignored and `.rs` with no parser) were each run and green at every commit; they were not chained in one shell string.

**Total deviations:** 4. **Impact:** none changes what 92-14 onward build on; (1) narrows what the tracer proves after the fixes.

## Auth gates

None.

## Known Stubs

None. `ProgressState::begin_run` takes an `Action` it does not read yet (the plan's signature); legendary's version used it for a per-action size this parser does not keep.

## Threat Flags

None. T-92-60: `Secret` Debug is `<redacted>` and a test pins each secret directly after a `SENSITIVE_FLAGS` word (`--code`, `--password`). T-92-61: launch lexing is the npm-faithful `split`, vector argv, a fixed-text refusal that never echoes input (tested with a planted secret). T-92-63: the parsers log nothing, `JsonFailure` prints only a length, `Credentials` Debug is `<redacted>`. T-92-64: floor consts equal the MANIFEST floors and tempdir copies fail on a bad manifest or one edited field; each delta checks the TS premise in the golden, and its case list is held equal to the cases whose golden shows it. T-92-65: a 1 MiB unterminated chunk leaves a tail of at most 64 KiB (unit test).

## Self-Check: PASSED

- The seven commits (`d31b3793bd`, `26b3fa53c3`, `34900b49d1`, `89ce651a24`, `414bcf79f4`, `a0c946897b`, `52c836af0b`) are ancestors of HEAD; `git rev-list --count 88fd2dba59..HEAD` is 7.
- `cargo test -p gamelib-gog` is green (lib 40, golden_argv 6, golden_parsers 14, output_transcripts 4, scaffold 30, captures 5); `cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings` and `cargo fmt --check -p gamelib-gog` are clean; `jest gogFixtureRedaction` 20 passed; `cargo tree -p gamelib-gog -e normal` lists no `shlex` or `gamelib-legendary`.
- `git status --porcelain` of `Cargo.toml`, `src/lib.rs`, `src/ctx.rs` and `src/testing.rs` of the crate is empty.
- `golden/parsers/deltas.json` is prettier-ignored (`--file-info`), and each of its four keys appears in `progress.rs` and `parser_deltas/mod.rs`.
- `graphify update .` ran.

## Owed forward

- 92-14: `run_gogdl` prepends `--auth-config-path <auth_json>` to `GogdlCommand::to_argv()`; golden_runner checks the rest of the request.
- 92-21: `progress_sink.rs` calls `begin_run`, `on_pipe_chunk`, `finish_run`, holds one `ResumeBaselines` per ctx, clears an app's baseline where games.ts:521 did, and compares golden/install progress emits through `tests/parser_deltas`.
- 92-24: builds `GogdlCommand::Launch` after resolving exe precedence, the `--` drop and the REDmod swap; replays golden/launch argv through it.
- 92-15 / 92-17 / 92-19 / 92-22 / 92-23: read gogdl output through `parse::output`; fix each quirk the table assigns you per D-13.
- 92-22: the any-arg save-sync case (`SaveSyncFlag` cannot express it) replays there as the closed-set fix; drop `UNEXPRESSIBLE` from `golden_argv.rs` when it does.
