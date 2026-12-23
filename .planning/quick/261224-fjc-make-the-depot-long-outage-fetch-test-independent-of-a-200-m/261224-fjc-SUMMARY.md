---
phase: quick-261224-fjc
plan: 01
status: complete
subsystem: gamelib-depot
tags: [tests, flake, tokio-clock]
requirements:
  - TODO-2026-12-19-depot-long-outage-fetch-test-flakes-under-load
key-files:
  modified:
    - src-tauri/crates/gamelib-depot/tests/fetch.rs
    - src-tauri/crates/gamelib-depot/src/fetch.rs
commits: 2
plan_head_before: 6de49588457a5964babafb1919a3b82e7d061513
plan_head_after: ca5cc25528a851c0df397febaac0f12e20f450f9
completed: 2026-12-24
---

# Quick 261224-fjc: depot outage tests no longer depend on real-time windows

The three transport-error tests in the depot fetch suite now move the tokio clock instead of racing a
200 ms or 300 ms real-time window. No production code changed; one doc comment in `src/fetch.rs` did.

## Commits

- `714212caa6` Task 1: both outage-window tests use `OUTAGE_QUIET` (600 s) and jump the clock past it.
- `ca5cc25528` Task 1b: `outage_exhaustion_reports_the_real_attempt_count` ends its 60 s transient budget
  from its own host, which jumps the clock on the fifth connection. The approach held.

No assertion line differs from the base commit, and there is no retry loop.

## Mutation and stall results

| Check | Result |
| ----- | ------ |
| Task 1, 250 ms stall per connection | both tests ok (2 passed) |
| Task 1, outage rule disabled | only `a_long_outage_after_fetching_began_demotes_no_host` fails, `left: 2` |
| Task 1, outage clock starts at construction | only `errors_before_any_success_...` fails, `left: 0` |
| Task 1b, 250 ms stall in both dropping hosts | 3 passed |
| Task 1b, message carries the configured budget | only `outage_exhaustion_...` fails, `reported 3 attempts` |
| Extra control: pre-1b version of the test under the stall | `outage_exhaustion_...` fails, `reported 3 attempts` |

Every mutation was restored; `git diff --exit-code` over both files was clean afterwards.

## Load loop and crate gates

- Load loop: 100 runs of all three tests with 60 `yes` burners on 30 cores, **0 failures**. The burners
  were started and stopped by the script. As the plan notes, load alone never reproduced the flake, so
  the stall rows above are the evidence.
- `cargo fmt -p gamelib-depot -- --check`: clean.
- `cargo test -p gamelib-depot --no-fail-fast`: exit 0, no failures, 2 ignored.
- `cargo +1.99.1 clippy -p gamelib-depot --all-targets -- -D warnings`: clean.
- Prettier: not run, it has no parser for `.rs`.
- `/tmp/gamelib-fjc-target` deleted.

## Deviations from plan

1. The Task 1 helper `skip_past_the_quiet_window()` became `skip_the_clock_past(window)` in Task 1b, which
   asked for it to take a duration. The plan's artifact list still names the old one.
2. Task 1b is a second commit, so `git show --stat HEAD` lists only the test file. The two files of
   `files_modified` are what `6de4958845..HEAD` lists.
3. Restoring mutated files (`git checkout --` as the plan's command does, and also `git restore`) ran the
   husky `post-checkout` hook, which did `pnpm i` and `pnpm download-helper-binaries` in this worktree.
   It left an installed `node_modules` and helper binaries here and no change in `git status`.
4. Added the control run in the table.
5. `graphify update .` was not run: `graphify-out/` is not tracked and this is a throwaway worktree.

## Seen, not changed

`cancel_during_an_outage_wait_returns_promptly` in the same file asserts a real-time bound of 100 ms. It
passed in every run here and is outside this item.

## Self-Check: PASSED

Both commits are ancestors of HEAD and both modified files exist.
