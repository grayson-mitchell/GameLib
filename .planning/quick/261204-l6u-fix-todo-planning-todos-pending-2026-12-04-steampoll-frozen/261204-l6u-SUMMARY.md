---
phase: quick-261204-l6u
plan: 01
subsystem: testing
tags: [rust, steampoll-cli, windows, test-harness, env_clear]
status: complete
requires: []
provides:
  - "tests/support/cleared_env.rs: clear(cmd) + WINDOWS_KEPT for gamelib-steampoll-cli's tests"
affects:
  - src-tauri/crates/gamelib-steampoll-cli/tests
tech-stack:
  added: []
  patterns:
    - "crate-local test support included by #[path = \"support/...\"] mod (gamelib-depot precedent)"
key-files:
  created:
    - src-tauri/crates/gamelib-steampoll-cli/tests/support/cleared_env.rs
    - .planning/todos/completed/2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp.md
  modified:
    - src-tauri/crates/gamelib-steampoll-cli/tests/cli.rs
    - src-tauri/crates/gamelib-steampoll-cli/tests/frozen_parity.rs
    - .planning/phases/83-native-seam-gamelib-core-and-process-shutdown-contract/deferred-items.md
  deleted:
    - .planning/todos/pending/2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp.md
decisions:
  - "The cleared-env helper is crate-local (tests/support/cleared_env.rs); it moves to gamelib-testutil when a second crate needs it"
  - "On Windows only, TEMP, TMP and SystemRoot cross the clear; no profile variable on any platform; nothing on Linux/macOS"
metrics:
  duration: ~15 min
  completed: 2026-12-04
actuals:
  tasks: 2
  commits: 2
plan_head_before: df3545311b1e4966c81f4789a53ef623ab384847
plan_head_after: 14cf913361146f2a58e2bba6368f4aec00228bfd
---

# Quick 261204-l6u: steampoll-cli tests pass the Windows temp basics back after clearing the env Summary

gamelib-steampoll-cli's cli.rs and frozen_parity.rs now spawn the CLI through one helper, `cleared_env::clear`. It
clears the environment and then, on Windows only, passes back TEMP, TMP and SystemRoot. A runtime guard test checks
that shape. The five replay tests that were red on a non-elevated Windows host (the replay's tempdir fell back to
`C:\Windows`) now pass.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 | 20ac345d7 | test(quick-261204-l6u): steampoll-cli tests pass TEMP, TMP and SystemRoot back after clearing the env on Windows |
| 2 | 14cf91336 | docs(quick-261204-l6u): close the frozen_parity Windows TEMP todo |

## Measured results (this non-elevated Windows host)

`cargo test -p gamelib-steampoll-cli --locked --no-fail-fast`:

| Step | unit | cli.rs | frozen_parity.rs | failing names |
| ---- | ---- | ------ | ---------------- | ------------- |
| Baseline (HEAD df3545311) | ok. 0 passed | FAILED. 5 passed; 4 failed | FAILED. 0 passed; 1 failed | 5 |
| RED (`clear` only clears) | ok. 0 passed | FAILED. 5 passed; 5 failed | FAILED. 0 passed; 1 failed | 6 |
| GREEN | ok. 0 passed | ok. 10 passed | ok. 1 passed | 0 |

- The baseline matched the plan's recorded HEAD values exactly. The failures said `replay: tempdir: Access is denied.
  (os error 5) at path "C:\\Windows\\.tmp…"`.
- At the RED step the guard panicked at cli.rs:210 with `TEMP is not passed back to the child`, `left: None`. The four
  replay tests and frozen_parity were still red with `Access is denied ... C:\\Windows\\.tmp…`. The expected
  dead-code warning on `WINDOWS_KEPT` appeared in the frozen_parity target, and only at this step.
- Leak gate: `exit=0`, then 0 `libraryfolders.vdf` under `.tmp*` directories newer than the marker. No `.tmp*`
  directory newer than the marker existed at all in `%TEMP%` (`cygpath -w /tmp` = `C:\Users\grays\AppData\Local\Temp`).
- ONE-HELPER gate: `1 1 1 2`.
- `cargo fmt --check` gave FMT-OK. `cargo +1.99.1 clippy --all-targets --locked` gave 0 warning or error lines (CLEAN).
- NO-SRC-OR-LOCK-CHANGE: Cargo.lock, the crate's Cargo.toml and `src/`, and the fixtures are untouched.
- Census of the other nine `env_clear` CLI test files (`--test cli`), unedited and matching the planning counts:
  engine 8, info 11, knownfix 9, launch 8, scan 5, steamcm 7, steamfiles 4, store 9, wine 5. All were ok, with
  0 FAILED.
- Task 2 checks: the pending todo is gone and the completed one has 1 `## Resolution (2026-12-04)`. deferred-items.md
  has 1 `261204-l6u` and line 8 is unchanged (1). `pnpm -s planning-gates` printed `12/12 planning gates passed.`, and
  the porcelain status of the three paths is 0 after the commit.
- `graphify update .` was run. Its output is gitignored.

## Deviations from Plan

None. The plan was executed exactly as written.

A note on history, not a deviation: git recorded the todo move in 14cf91336 as a delete plus an add, not a rename,
because the appended Resolution makes the file about 2.5 times its original size. `git mv` was used, and the content
is the original file with the Resolution appended.

## Owed, not observed here

- The Linux and macOS legs, where the helper adds nothing and the guard asserts an empty set. They run on
  rust-test.yml:143.
- CI's windows-latest runner is elevated, so it could not show the original red.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-steampoll-cli/tests/support/cleared_env.rs
- FOUND: .planning/todos/completed/2026-12-04-steampoll-frozen-parity-red-on-windows-without-temp.md
- FOUND: commits 20ac345d7 and 14cf91336 (`git rev-list --count df3545311..HEAD` = 2)
