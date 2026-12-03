---
phase: quick-261204-bju
plan: 01
status: complete
subsystem: build / rust CLIs
tags: [cargo, features, test-doubles, gamelib-info-cli, gamelib-engine-cli, gamelib-wine-cli]
requires: []
provides:
  - "gamelib-info-cli, gamelib-engine-cli and gamelib-wine-cli build alone with no library test feature"
  - "per-CLI opt-in `replay` feature, on under `cargo test` via a self dev-dependency"
affects: [gamelib-info, gamelib-engine, gamelib-wine, gamelib-shell (via feature unification)]
tech-stack:
  added: []
  patterns: ["self dev-dependency turning a CLI-local feature on under cargo test, made valid by a doc-only src/lib.rs"]
key-files:
  created:
    - src-tauri/crates/gamelib-info-cli/src/lib.rs
    - src-tauri/crates/gamelib-engine-cli/src/lib.rs
    - src-tauri/crates/gamelib-wine-cli/src/lib.rs
    - .planning/todos/completed/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md
  modified:
    - src-tauri/crates/gamelib-info-cli/Cargo.toml
    - src-tauri/crates/gamelib-info-cli/src/main.rs
    - src-tauri/crates/gamelib-engine-cli/Cargo.toml
    - src-tauri/crates/gamelib-engine-cli/src/main.rs
    - src-tauri/crates/gamelib-wine-cli/Cargo.toml
    - src-tauri/crates/gamelib-wine-cli/src/main.rs
    - src-tauri/crates/gamelib-wine/Cargo.toml
    - src-tauri/Cargo.lock
  deleted:
    - .planning/todos/pending/2026-12-04-engine-wine-and-info-clis-enable-a-testing-feature.md
decisions:
  - "--replay moves into each CLI's opt-in `replay` feature (-> the library's `testing`); the libraries' Replay stays test-only. Ungating Replay, deleting --replay, and a CI --features flag were rejected."
  - "A default build refuses --replay with exit 2 rather than ignoring it, so a replay run never reaches the live network."
metrics:
  duration: "~45 min"
  completed: 2026-12-04
actuals:
  tokens: 4800
  tasks: 3
  commits: 3
plan_head_before: ab527bf0c011afaf180acc81786abc7629cd6b89
plan_head_after: ec35e9c87bd5f1fa079bfd7f025beab86dd3dc6e
---

# Quick 261204-bju Plan 01: engine, wine and info CLIs stop enabling library test features Summary

The three CLIs now take featureless normal dependencies on gamelib-info / gamelib-engine / gamelib-wine. `--replay`
lives behind each CLI's own `replay` feature, which is off in `cargo build`, on in `cargo test` through a self
dev-dependency, and refused with exit 2 in a default build. engine-cli and wine-cli use their own `FixedClock(u64)`.
`cargo tree --workspace -e normal,build,features` went from 5 `feature "testing"` lines to 0.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 (tracer) | 64ffff292 | fix(quick-261204-bju): gamelib-info-cli builds without gamelib-info's test feature |
| 2 | 13fe901eb | fix(quick-261204-bju): gamelib-engine-cli and gamelib-wine-cli build without the libraries' test features |
| 3 | ec35e9c87 | docs(quick-261204-bju): close the engine, wine and info CLI testing-feature todo |

## Baseline (Step 0, HEAD ab527bf0c, before any edit)

Matched planning (d824a0ace) exactly. Sibling 261204-bjt's 4 commits touched none of these paths.
- info-cli `ok. 21 passed` / `ok. 11 passed`; engine-cli `ok. 0` / `ok. 8`; wine-cli `ok. 0` / `ok. 5`; gamelib-wine
  14 `test result: ok` lines. Every failing-name set was empty.
- `cargo tree` testing lines: info-cli 1, engine-cli 1, wine-cli 3, workspace 5.

## RED evidence

- info-cli, `features` key dropped: `error[E0432]: unresolved import gamelib_info::http::Replay` at main.rs:45:32
  (1 error).
- engine-cli: 5 errors. E0432 `gamelib_engine::fetch::Replay` at main.rs:25:36, E0432 `gamelib_engine::testing` at
  :26:21, and E0277 (`the size for values of type str`) at :97:17, :97:13 and :119:25.
- wine-cli: the same 5 at main.rs:26:36, :27:21, :100:17, :100:13 and :123:25.

## Verification (all on this Windows host, every check from the plan's `<verify>` blocks)

- Solo builds: `gamelib-info-cli BUILT 0`, `gamelib-engine-cli BUILT 0`, `gamelib-wine-cli BUILT 0`.
- `cargo tree`: info-cli default=1 testing=0 (NO-TEST-FEATURE); engine-cli default=1 testing=0; wine-cli default=2
  testing=0; workspace default=6 testing=0, so WORKSPACE-CLEAN.
- Probes (on a mktemp `--user-data`, which was still empty afterwards, then deleted):
  - Each default build printed `--replay needs a build with the replay feature: cargo build -p <cli> --features replay`
    and exited 2.
  - Each `--features replay` build printed `cannot load the replay case: cannot read exchanges.json: entity not found`
    (info) or `cannot read exchanges.json: entity not found` (engine, wine) and exited 2.
  - A bad `--now-ms` printed `--now-ms must be a whole number of milliseconds` with exit 2 (engine, wine).
    `engine_pins --now-ms 1` printed `{` and exited 0.
- Tests: info-cli 4 lines (`ok. 0`, `ok. 21`, `ok. 11`, `ok. 0`); engine-cli ok=4 with `ok. 8 passed`; wine-cli ok=4
  with `ok. 5 passed`; gamelib-wine ok=14, no FAILED. Every suite printed SAME-FAILURES (empty set).
- Census asserts: Task 1 `0 2 1`, Task 2 `0 0 3 2`. The libraries' `Replay` stays gated (http.rs 2 cfg lines,
  fetch.rs 3). Task 3's comment-free census is 0 (4 at HEAD).
- rustfmt `--check` clean. clippy 1.99.1: info-cli `0 0`, engine/wine `0 0 0`, so CLEAN (confirmed the runs completed
  with `Finished`).
- Cargo.lock vs base: exactly `+ "gamelib-engine-cli",`, `+ "gamelib-info-cli",`, `+ "gamelib-wine-cli",`. No library
  `src/` or CLI `tests/` file changed (stat 0 lines).
- `npx jest src/backend/__tests__/cargoFeatures.test.ts`: `Tests: 12 passed, 12 total` (after both Task 1 and Task 2).
- `pnpm -s planning-gates`: `12/12 planning gates passed.`
- Todo: pending is absent, completed has 1 `## Resolution (2026-12-04)`, and both paths are clean after the commit.

## Guard mutations (self dev-dependency's feature list set to `[]`, `cargo test -p <cli> --test cli --locked`)

- info-cli: `FAILED. 10 passed; 1 failed` (replay_failure_is_reported_even_when_the_op_is_unknown).
- engine-cli: `FAILED. 5 passed; 3 failed` (a_missing_replay_case_exits_two,
  replay_fails_the_run_on_an_exchange_the_op_never_requested,
  replay_passes_when_the_leftover_exchange_is_ts_only_and_home_is_accepted).
- wine-cli: `FAILED. 3 passed; 2 failed` (a_missing_replay_case_exits_two,
  home_and_replay_flags_are_accepted_ahead_of_the_op_error).
- Each was restored with `cp` from a scratchpad copy and re-ran green (11, 8 and 5 passed). Cargo.lock was unchanged by
  the mutation.

## Deviations from Plan

None in behaviour. Two small notes:
- In engine/wine main.rs the module-doc sentence is a separate two-line addition at the end of the `op` description,
  placed just before `anything else:`. It is not woven into the existing wrapped paragraph.
- The ledger file was written after Task 1's edits but before its commit. HEAD was still the base (ab527bf0c), so the
  measured count is unaffected.

## TDD Gate Compliance

- RED: each CLI's solo build failed to compile with only the feature key dropped (errors above). That is the failing
  check before the fix. These are compile-gate tasks, so there is no separate RED test commit.
- GREEN: the same solo builds pass warning-free, and the existing replay tests are proven load-bearing by the guard
  mutations.

## Known Stubs

None.

## Threat Flags

None. The doc-only lib targets carry no code. The refusal closes T-bju-02.

## Residual (as recorded in the Resolution)

- A default build's `USAGE` still lists `[--replay <case-dir>]`, unchanged so cli.rs's usage assertions hold.
- Not enforced in CI: rust-test.yml:143 and the `--workspace --all-targets` clippy ratchet both activate
  dev-dependencies. Only a solo `cargo build -p <cli>` or the workspace `cargo tree` sees a regression. No gate added.

## Self-Check: PASSED

- FOUND: the three `src/lib.rs` files, and the completed todo. The pending todo is absent.
- FOUND commits: 64ffff292, 13fe901eb, ec35e9c87 (`git rev-list --count ab527bf0c..HEAD` = 3).
