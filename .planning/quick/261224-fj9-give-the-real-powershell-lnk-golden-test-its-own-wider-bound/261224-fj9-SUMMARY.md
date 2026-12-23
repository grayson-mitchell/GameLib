---
phase: quick-261224-fj9
plan: 01
subsystem: testing
tags: [rust, powershell, windows, flake, gamelib-shortcuts]
status: complete
completed: 2026-12-24
requirements-completed: []
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-shortcuts/tests/golden_windows.rs
key-decisions:
  - 'The wider bound is a test-side SpecRunner wrapper; lnk.rs and its 30 s cap are unchanged'
actuals:
  tokens: 1948
  tasks: 1
  commits: 1
commits: 1
plan_head_before: 491b8571b3ee9d652fead257d8b46238bade0d93
plan_head_after: 810514b522ca7d79e2936198a352692d303c2737
---

# Quick 261224-fj9: a 120 s bound for the real-PowerShell .lnk tests

All three real PowerShell runs in `golden_windows.rs` now get 120 s each. The app's cap is still 30 s.

## What changed

Commit `810514b522`, one file.

- `REAL_POWERSHELL_BOUND` (120 s) and `WideBound<R>`, a `SpecRunner` that asserts the incoming timeout is `WRITE_SHORTCUT_TIMEOUT`, replaces only the timeout, and panics naming `120s` if the run times out.
- Both `a_real_...` tests use `WideBound(SpecProcRunner)`: the write in the first, the seed spawn and the re-add in the second.
- Two new tests of the wrapper that run on every OS.
- The module header and the `PSModulePath` comment are updated.

## Checks

| Check | Result |
| ----- | ------ |
| `cargo test -p gamelib-shortcuts` (macOS) | pass: 278 tests, 0 failed, including both `the_wide_bound_*` tests and the env golden replay |
| `cargo +1.99.1 clippy --all-targets -D warnings` (macOS) | pass |
| `cargo fmt --check` | pass |
| `cargo test --no-run`, `x86_64-pc-windows-gnu`, `golden_windows` | pass (compiles) |
| `cargo clippy -D warnings`, `x86_64-pc-windows-gnu`, stable toolchain | pass |
| `WideBound(SpecProcRunner)` count >= 1 | pass (2) |
| bare `SpecProcRunner` uses == 0 | pass (0) |

No prettier check: prettier has no parser for `.rs`. The pre-commit hook also reported prettier not found in this worktree and skipped it.

## Mutation check

Removed the line `spec.timeout = Some(REAL_POWERSHELL_BOUND);` and ran `golden_windows`: 8 passed, 1 failed. `the_wide_bound_changes_only_the_timeout` failed with `left: Some(30s)`, `right: Some(120s)`. The line was restored and the file's checksum matched the one taken before the mutation.

## Not proved on this Mac

- That the two real tests pass on Windows. This Mac cannot run Windows PowerShell; it only built them, for the gnu target. A `rust-test.yml` Windows leg that reaches `golden_windows` must show both `a_real_...` tests as `ok`.
- That the flake is gone. One green leg would not show it; a leg where a single run takes more than 30 s and still passes would.
- The plan warns that the next Windows leg may stop before this test (the 60-minute step limit, in gamelib-legendary). That is outside this item and was not checked here.
- The CI timings and run numbers behind the 120 s figure come from the plan and were not re-checked.

## Deviations from Plan

None in the code. Skipped from the standard executor steps, as the dispatch prompt and plan require: STATE.md, ROADMAP.md, the todo and the `.planning/WINDOWS.md` ledger were not written. `graphify update .` was not run because this worktree has no `graphify-out/`.

## Self-Check: PASSED

`golden_windows.rs` is the only file in `810514b522`, the commit is on `worktree-agent-ad73730489f8a3fb2`, it deletes no file, and both `gamelib-261224-fj9-*` target folders are deleted.
