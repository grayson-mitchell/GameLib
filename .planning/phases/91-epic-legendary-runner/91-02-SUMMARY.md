---
phase: 91-epic-legendary-runner
plan: 02
subsystem: infra
tags: [rust, legendary, epic, dispatch, cli, stub-harness, cargo-workspace]

requires:
  - phase: 88.3
    provides: gamelib-launch (LaunchCtx, call_runner, run_abort) the new crate wraps
provides:
  - "gamelib-legendary: Tauri-free lib with dispatch/dispatch_sync, OPS, CLI_ONLY_OPS, guarded, LegendaryCtx, LegendaryPaths, disk::user"
  - "gamelib-legendary-cli: ops / op <name> <json-args> --user-data <dir> front end"
  - "legendary_is_logged_in end to end through dispatch and the CLI (the tracer)"
  - "gamelib-legendary-stub (harness feature only): replays a transcript case directory through the real runner"
  - "both crates registered in the workspace, Cargo.lock, EXPECTED_LOCKFILE_CRATE_NAMES and the rust-test.yml -p line"
affects: [91-03, 91-11, 91-12, 91-13, 91-14, 91-15, 91-16, 91-17, 91-18, 91-19]

actuals:
  tokens: 15700
  tasks: 2
  commits: 2
plan_head_before: 2c8fc7aa84cdcb3588af66da1893d6968736f307
plan_head_after: f1241d6b5df81dd13c345dc2c45426600d142435

tech-stack:
  added: []
  patterns:
    - "dispatch decodes the whole argument list as a JSON array through a deny_unknown_fields struct (NoArgs), failing to the fixed <op>:bad-args"
    - "OPS holds ops with an app channel, CLI_ONLY_OPS the rest; an op moves in the commit that gives it a channel"
    - "stub binary behind required-features = [harness] with a self dev-dependency enabling testing and harness"

key-files:
  created:
    - src-tauri/crates/gamelib-legendary/Cargo.toml
    - src-tauri/crates/gamelib-legendary/src/lib.rs
    - src-tauri/crates/gamelib-legendary/src/ctx.rs
    - src-tauri/crates/gamelib-legendary/src/disk/mod.rs
    - src-tauri/crates/gamelib-legendary/src/disk/user.rs
    - src-tauri/crates/gamelib-legendary/src/bin/legendary_stub.rs
    - src-tauri/crates/gamelib-legendary/tests/scaffold.rs
    - src-tauri/crates/gamelib-legendary-cli/Cargo.toml
    - src-tauri/crates/gamelib-legendary-cli/src/main.rs
    - src-tauri/crates/gamelib-legendary-cli/tests/cli.rs
  modified:
    - src-tauri/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/README.md
    - src/backend/__tests__/cargoFeatures.test.ts
    - .github/workflows/rust-test.yml

key-decisions:
  - "TEST_OPS (echo, panic) are gated on the `testing` feature rather than cfg(test), so the integration test in tests/scaffold.rs can reach them; the scaffold test asserts they never enter OPS or CLI_ONLY_OPS"
  - "guarded races the op against gamelib_launch's engine shutdown token (ctx.launch.engine.shutdown) and registers as `legendary`, so runner calls and ops share one shutdown and one abort table"
  - "The CLI ops command lists OPS then CLI_ONLY_OPS; the library's `ops` answer is the union"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "gamelib-legendary and gamelib-legendary-cli exist, are Tauri-free, and nothing but the CLI depends on the library"
    requirement: STO-01
    verification:
      - kind: command
        ref: "cargo tree --workspace -i gamelib-legendary --edges normal --prefix none lists only gamelib-legendary-cli"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/cargoFeatures.test.ts#the full unique crate-name set in Cargo.lock matches the checked-in pin"
        status: pass
    human_judgment: false
  - id: D2
    description: "dispatch contract: sorted/unique/disjoint/prefixed op lists, unknown op text, fixed bad-args that never echo input, panic and shutdown answers"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/scaffold.rs#bad_args_answer_the_fixed_text_and_never_echo_the_input"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/scaffold.rs#a_panicking_op_answers_panic"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/scaffold.rs#a_cancelled_token_answers_shutdown_and_starts_no_work"
        status: pass
    human_judgment: false
  - id: D3
    description: "legendary_is_logged_in through dispatch and through the CLI (false, then true once user.json is written)"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/scaffold.rs#is_logged_in_follows_the_user_json_file"
        status: pass
      - kind: integration
        ref: "src-tauri/crates/gamelib-legendary-cli/tests/cli.rs#is_logged_in_follows_user_json_under_the_given_user_data"
        status: pass
    human_judgment: false
  - id: D4
    description: "LegendaryPaths matches the TS deriveLegendaryPaths layout, including the snap config home"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/scaffold.rs#the_derived_layout_matches_the_typescript_one"
        status: pass
    human_judgment: false
  - id: D5
    description: "The harness stub replays a transcript case through the real call_runner (per-pipe text, exit code, signal, record file) and a held stub is ended by run_abort"
    requirement: STO-01
    verification:
      - kind: integration
        ref: "src-tauri/crates/gamelib-legendary/tests/scaffold.rs#a_case_is_replayed_to_each_pipe_with_its_exit_code_and_a_record"
        status: pass
      - kind: integration
        ref: "src-tauri/crates/gamelib-legendary/tests/scaffold.rs#a_held_stub_is_ended_by_run_abort"
        status: pass
    human_judgment: false
  - id: D6
    description: "Windows and macOS legs of the new tests (three-OS CI is owed for this overnight run; only macOS ran locally)"
    verification: []
    human_judgment: true
    rationale: "No push tonight (D-32); the three-OS rust-test.yml run is owed"

duration: 25min
completed: 2026-11-29
status: complete
---

# Phase 91 Plan 02: The legendary crate pair and transcript stub Summary

**Tauri-free `gamelib-legendary` with the README section 2 dispatch contract, `legendary_is_logged_in` proven through dispatch and the new CLI, and a `harness`-only stub that replays recorded transcripts through the real `call_runner`**

## Performance

- **Duration:** ~25 min
- **Completed:** 2026-11-29
- **Tasks:** 2
- **Files modified:** 15 (10 created, 5 modified)

## Accomplishments

- `gamelib-legendary` (`dispatch`, `dispatch_sync`, `guarded`, `OPS = []`, `CLI_ONLY_OPS = ["legendary_is_logged_in"]`) and `gamelib-legendary-cli` (`ops`, `op <name> <json-args> --user-data <dir>`), built the way `gamelib-launch-cli` builds its contexts, never reading the real profile.
- `LegendaryPaths::derive` reproduces the TS layout (config dir, `user.json`, `installed.json`, `third-party-installed.json`, `metadata/`, `assets.json`, `overlay_*.json`, `redist/legendary`, default `eos_overlay`) and the snap `<XDG_CONFIG_HOME>/legendary` variant from handed-in roots; `LegendaryCtx::new` spawns and waits on nothing.
- Registered everywhere the crate checklist requires in the same commit as the regenerated `Cargo.lock`: workspace members, `EXPECTED_LOCKFILE_CRATE_NAMES`, the `rust-test.yml` `-p` line (and step name), and the crates README.
- `gamelib-legendary-stub` replays `chunks.json` per pipe (delay capped at 5 ms), writes argv and `LEGENDARY_CONFIG_PATH` to a record file, and exits by code, by a raised signal, or holds until killed. It is never built without `harness` (verified: `cargo build -p gamelib-legendary` produces no stub).

## Task Commits

1. **Task 1: Tracer, `legendary_is_logged_in` through dispatch, the CLI and CI** - `0cd191ca6` (feat)
2. **Task 2: The `gamelib-legendary-stub` harness binary** - `f1241d6b5` (feat)

## Decisions Made

- Test-only ops live behind the `testing` feature (not `cfg(test)`) so the integration test can drive them; `gamelib-legendary` never enables `testing` in a release build.
- `guarded` uses the launch engine's shutdown (`ctx.launch.engine.shutdown`) so one shutdown token covers both ops and runner calls.
- Task 1 also touched `src-tauri/crates/README.md` (crate list and CI line), not in the plan's file list; it is the crate-checklist doc and passes prettier.

## Decisions made overnight

- Tracer feedback gate (end-of-phase mode, automated-only `<verify>`): re-ran the tracer verify end to end instead of raising a checkpoint; it passed, so expansion (Task 2) proceeded.
- `tempfile` added as a dev-dependency (already in `Cargo.lock`) for the stub tests' case directories; no new third-party crate enters the tree.

## Deviations from Plan

None - plan executed exactly as written, apart from the README doc update noted above and an `rustfmt` pass on the new test file after the first fmt check failed.

## Issues Encountered

None.

## Verification Evidence

- `cargo test -p gamelib-legendary -p gamelib-legendary-cli` and `--features harness`: 14 scaffold tests + 6 CLI tests pass.
- `cargo clippy ... --all-targets -- -D warnings` and `cargo fmt --check`: clean (with and without `--features harness`).
- `cargo tree --workspace -i gamelib-legendary --edges normal --prefix none`: only `gamelib-legendary-cli` depends on it.
- `pnpm exec jest --runTestsByPath src/backend/__tests__/cargoFeatures.test.ts`: 12 pass. `npx prettier --check` over the README, `cargoFeatures.test.ts` and `rust-test.yml`: clean (`.rs`/`Cargo.toml` have no prettier parser).
- `grep -cE '^(tauri|keyring|shlex) *=' gamelib-legendary/Cargo.toml`: 0.

## Owed

- Three-OS CI (`rust-test.yml` on Windows and Linux) has not run; only macOS ran locally. The signal-raise test is unix-only (`#[cfg(unix)]`); the other stub tests are written to run on all three.

## Known Stubs

None. `src/bin/legendary_stub.rs` is the intended harness binary, not a placeholder.

## Next Phase Readiness

Later Rust plans (91-11 to 91-18) add ops to `gamelib-legendary`; 91-03 writes the transcript case directories the stub replays (`chunks.json` + `meta.json` `exit`/`hold`); 91-14 moves install and update into `OPS` for 91-19's channels.

## Self-Check: PASSED

- All ten created files exist on disk; commits `0cd191ca6` and `f1241d6b5` are on `phase/91-epic-legendary-runner`.
- `git rev-list --count 2c8fc7aa8..HEAD` = 2 before this SUMMARY commit.
