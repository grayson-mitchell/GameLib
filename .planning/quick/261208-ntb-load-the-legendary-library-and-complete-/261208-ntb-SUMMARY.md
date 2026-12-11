---
phase: quick-261208-ntb
plan: 01
subsystem: legendary
tags: [rust, gamelib-legendary-cli, gamelib-legendary, library, runner-host]
requires: []
provides:
  - "gamelib-legendary-cli loads the Epic library from disk before every op except legendary_library_init"
  - "gamelib_legendary::RUNNER_HOST_OPS (20 ops), used by the CLI and guarded by a route source scan"
affects: [gamelib-legendary-cli, gamelib-legendary]
tech-stack:
  added: []
  patterns: ["source-scan test over `route` keeps a public op list honest"]
key-files:
  created:
    - .planning/todos/pending/2026-12-08-legendary-app-context-never-loads-the-library.md
  modified:
    - src-tauri/crates/gamelib-legendary-cli/src/main.rs
    - src-tauri/crates/gamelib-legendary-cli/tests/cli.rs
    - src-tauri/crates/gamelib-legendary/src/lib.rs
    - src-tauri/crates/gamelib-legendary/tests/scaffold.rs
decisions:
  - "The load is run through the legendary_library_init op (dispatch_sync), not library::init directly, so it runs under guarded"
  - "Every op but legendary_library_init loads first; no per-op skip list"
metrics:
  tasks: 3
  completed: 2026-12-08
status: complete
actuals:
  tokens: 14000
  tasks: 3
  commits: 3
plan_head_before: 5046679b0bfc82e4a5a0624a4a0ef7e69b943da2
plan_head_after: 4f790b7e196abe8b1fbc31f9cf5d694193aef41e
---

# Quick 261208-ntb: Load the legendary library and complete the host list Summary

Every `gamelib-legendary-cli op` now loads the Epic library from disk first (gap A), and the CLI's runner-host list is replaced by one crate constant `RUNNER_HOST_OPS`, checked against `route` by a source scan (gap B).

## Commits

| Task | Commit | Files |
| ---- | ------ | ----- |
| 1 (tracer) library load before each op | b1d41ae5c | gamelib-legendary-cli/src/main.rs, tests/cli.rs |
| 2 RUNNER_HOST_OPS + route scan + CLI uses it | 545656e4a | gamelib-legendary/src/lib.rs, tests/scaffold.rs, gamelib-legendary-cli/src/main.rs, tests/cli.rs |
| 3 todo for the app-side twin | 4f790b7e1 | .planning/todos/pending/2026-12-08-legendary-app-context-never-loads-the-library.md |

## RED runs

- Task 1: `game_info_finds_a_title_of_the_seeded_library` failed before the change on the stderr assertion: the run carried `was not found in library` (the answer was `null`).
- Task 2: `an_eos_op_is_handed_the_runner_host` failed before the change with exit 2 and `legendary_eos_remove:bad-args`; after it, exit 0 and stdout `false`.

## Mutation check (not committed)

Deleted `legendary_eos_remove` from `RUNNER_HOST_OPS`. `runner_host_ops_are_exactly_the_route_arms_that_decode_a_host` failed (the scan's host-taking set held `legendary_eos_remove`, the list did not) and the sorted/length test failed too (19 entries, not 20). Restored; both pass.

## Final test counts

- `cargo test -p gamelib-legendary-cli`: unit 4 passed, `tests/cli.rs` 10 passed, 0 failed.
- `cargo test -p gamelib-legendary --test scaffold`: 15 passed, 0 failed.
- `cargo fmt -p gamelib-legendary -- --check` and `-p gamelib-legendary-cli -- --check`: clean. `cargo clippy -p gamelib-legendary -p gamelib-legendary-cli --all-targets`: no warnings.
- `pnpm planning-gates`: 12/12 passed.
- Prettier omitted: all code paths are `.rs` (no parser); the todo is under `.planning/` (ignored).

## Deviations from Plan

None. The plan executed as written. `git.allow_default_branch_commits` is true in `.planning/config.json`, so the commits went to main as intended.

## Known Stubs

None.

## Threat Flags

None.

## Self-Check: PASSED

All four code files and the todo exist; commits b1d41ae5c, 545656e4a, 4f790b7e1 are on main.
