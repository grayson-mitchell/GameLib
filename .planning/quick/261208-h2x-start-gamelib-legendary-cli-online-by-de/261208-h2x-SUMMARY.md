---
phase: quick-261208-h2x
plan: 01
subsystem: gamelib-legendary-cli
tags: [rust, cli, legendary, online, logging]
requires: []
provides:
  - gamelib-legendary-cli engine online by default, --offline flag
  - CLI log lines on stderr (stdout stays the op's JSON result)
affects: [Phase 91 UAT test 5]
tech-stack:
  added: []
  patterns: [parse_options/build_ctx split, StderrLog implementing LaunchLogSink + EngineLog]
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-legendary-cli/src/main.rs
    - src-tauri/crates/gamelib-legendary-cli/tests/cli.rs
    - src-tauri/crates/gamelib-legendary-cli/Cargo.toml
    - src-tauri/Cargo.lock
decisions:
  - "One StderrLog type serves both LaunchLogSink and EngineLog; submit delegates to GamelibLogSink so per-game batches are dropped, not printed"
status: complete
metrics:
  tasks: 2
  completed: 2026-12-08
actuals:
  tokens: 9000
  tasks: 2
  commits: 2
plan_head_before: 60570c8b08f21143b4de30312fe9bbe6e69a6ca9
plan_head_after: d01e347c8
---

# Phase quick-261208-h2x Plan 01: gamelib-legendary-cli online by default Summary

The CLI engine now starts online (`EngineCtx::with_online(true)`) unless `--offline` is passed, and every general and engine log line of a run is printed on stderr, so an offline skip says why.

## Commits

- `d5d2afeb2` fix(quick-261208-h2x): start gamelib-legendary-cli online by default, add --offline
- `d01e347c8` fix(quick-261208-h2x): print gamelib-legendary-cli log lines on stderr

(Two unrelated `docs(90.1)` commits, `2cb19b811` and `3dde5996f`, landed on `main` from elsewhere while this ran. `git rev-list` over the whole range gives 4; only the two above are this plan's, hence `commits: 2` and `plan_head_after` at `d01e347c8`.)

## What changed

- Task 1 (tracer): `run_op` split into `parse_options` (`CliOptions { user_data, home, bundled_fixes, online }`) and `build_ctx`. `--offline` is a bare flag, read anywhere after `<json-args>`. `parse_options` still runs first, so a missing `--user-data` is 64 before a non-array `<json-args>` is 2. Doc comment and `USAGE` name `[--offline]` and say what it changes.
- Task 2: `StderrLog` implements `LaunchLogSink` (`general` -> `eprintln!`; `stamp`/`submit` delegate to `GamelibLogSink`) and `EngineLog`; wired with `with_log_sink` and `with_log`. `stderr_line` formats `<LEVEL> [<prefix>] <msg>` with CR/LF escaped. `gamelib-log` added as a path dependency.

## RED observations

- Task 1: the unit tests failed to compile (`cannot find function parse_options` / `build_ctx`, 4 errors). The cli.rs `--offline` position test was not run separately before GREEN; the plan expected it might already pass because unknown trailing args were ignored.
- Task 2: the unit test and the cli.rs test were written together with the implementation in one pass, so the RED run was not taken separately. The plan's expectation (compile failure for `stderr_line`; stderr assertion failing under the default sink) was not independently observed.

## Verification (final)

- `cargo test -p gamelib-legendary-cli`: bin unit harness 3 passed (baseline 0), tests/cli.rs 8 passed (baseline 6). Stop rule did not fire: the six original cli.rs tests pass with assertions intact (only edit: one added case in `usage_errors_exit_64`).
- `cargo fmt -p gamelib-legendary-cli -- --check`: exit 0. `cargo clippy -p gamelib-legendary-cli --all-targets`: 0 findings in the crate's files.
- `[--offline]` count in main.rs: 2 (doc comment, USAGE).
- Lock diff: one line, `+ "gamelib-log",` in the `gamelib-legendary-cli` dependency list (`git diff --numstat` = `1 0`).
- `cargoFeatures.test.ts`: 1 suite, 25 tests passed.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Escape characters mangled by the editing script**
- **Found during:** Task 2
- **Issue:** My first write of `stderr_line` and its unit test put real CR/LF characters into the Rust source (a char literal containing a newline, plus stray lone CRs), because backslash escapes were consumed by the scripting layer.
- **Fix:** Rewrote those lines with proper `'\r'`/`'\n'`/`"\\r"` escapes before the first test run; file normalized to LF. Caught before commit; no committed file was affected.
- **Files modified:** src-tauri/crates/gamelib-legendary-cli/src/main.rs

Otherwise the plan was executed as written.

## Deferred

None. Item 5 (stderr log routing) was done, not deferred.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

- main.rs, cli.rs, Cargo.toml and Cargo.lock modified as listed; `d5d2afeb2` and `d01e347c8` exist in `git log`.
- The three operator-edited files (`boot_bounds.rs`, `steamLoginPollLifecycle.test.tsx`, `91-UAT.md`) are still ` M` and were never staged.
- `graphify update .` was started in the background after Task 2 (local only, graphify-out is gitignored).
