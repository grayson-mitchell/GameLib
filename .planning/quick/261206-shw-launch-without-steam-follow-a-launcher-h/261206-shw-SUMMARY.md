---
phase: quick-261206-shw
plan: 01
subsystem: steam-launch
tags: [rust, gamelib-steamlaunch, launch-without-steam, launcher-handoff, paradox]
requires: [90.2-34]
provides:
  - "The launch-without-Steam follow tracks a launcher the game declares (Paradox, darwin)"
  - "The needs-Steam notice for a declared game waits for the follow"
affects: [steam-launch, stop]
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
    - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
    - src-tauri/crates/gamelib-steamlaunch/tests/launch_handoff.rs
    - .planning/todos/completed/2026-12-06-steam-launch-watch-does-not-follow-a-handoff-and-logs-no-launch.md
decisions:
  - "A launcher successor is recognised by a game-declared root (launcher-settings.json -> Paradox Interactive folder) plus a start-stamp rule; argv, the parent chain and LaunchServices were rejected"
status: complete
commits: 3
plan_head_before: 975ca71c1
plan_head_after: a8a5165df
actuals:
  tokens: 7000
  tasks: 3
  commits: 3
---

# Phase quick-261206-shw Plan 01: Launch without Steam follows a launcher hand-off Summary

A game launched without Steam whose install folder carries Paradox's `launcher-settings.json` is now followed into the Paradox Launcher on macOS, with playing held through the hand-off and the needs-Steam notice decided by the follow instead of at the exit.

## What was built

- `watch.rs`: `LauncherRoot` and `Handoff` (launcher, after_stamp, on_no_successor). `start_follow` takes a `Handoff`. When the claim and the install folder show nothing, the follow scans the launcher root with the unchanged procscan and keeps pids stamped at or after the launch process. A new log line names the launcher and counts only. The owed notice is called only at `WindowEnded`, before `done`, and dropped on every other end (including Stop).
- `direct.rs`: a one-entry known-launcher table (Paradox, darwin), a pure `launcher_settings_declare` parser, the leader's `GameStarted.stamp` shared with the exit callback, and the deferred notice (an early exit of a declared game). Undeclared games keep the notice at the exit, before `start_follow`.
- `launch_handoff.rs`: a time-scripted process table, a readable `launcher-settings.json`, an ordered emit record. Tracer test plus four edge tests (already-open launcher with args-only and sibling-folder decoys, undeclared app, Stop boundary, late exit).
- The 90.2-39 hand-off todo is closed in `completed/` with a Resolution note and its frontmatter unchanged.

## Test results

- Step-0 clippy (`-D warnings`, all targets, before any edit): empty output (clean).
- Before: lib 72 passed, `launch_handoff` 12 passed, every other crate test binary ok.
- After: lib 73 passed (adds `launcher_settings_declare_the_paradox_launcher`), `launch_handoff` 17 passed (15 consecutive runs, no flake), every other binary ok. Goldens `direct_launch`, `launch_watch`, `stop` byte-identical to 05f47e16f, no `deltas.json` entry. Clippy and `cargo fmt --check` clean. `pnpm planning-gates`: 12/12.
- RED run (tests only against the old code): 13 passed, 4 failed (the tracer and three of the four edge tests; the undeclared-app test passes by design on old code).
- The edge tests that passed first time against the new code: all four (a), (b), (c), (d). No code fix was needed after the tracer went green.

## Commits

- 614f14e2d `test(quick-261206-shw)`: RED, tests (tracer and all four edge tests)
- ad2701c50 `fix(quick-261206-shw)`: watch.rs and direct.rs, GREEN, with the parser unit test
- a8a5165df `docs(quick-261206-shw)`: the todo move and Resolution

## Deviations from Plan

**1. [Sequencing] Edge tests landed in the RED commit.** The plan put the four edge tests in Task 2's commit. They share the world extension with the tracer, so all five were written and committed together before the fix. The RED run therefore showed 4 failures rather than 1. Task 2 became verification plus the parser unit test (committed with the fix). No code or test content differs from the plan.

**2. [Scope note] Commit count.** `commits: 3` is the three commits of this task, counted by hash. A `rev-list` from the plan-time base would also count the other session's commits on main.

Otherwise the plan was executed as written. No auth gates. No enrich.rs or golden/enrich failures were seen (the other session's enrich work was committed before the run).

## Known Stubs

None.

## Threat Flags

None. The only new surface is a bounded (64 KiB) read of `launcher-settings.json` and a second bounded `ps` through procscan; no value from the file reaches a path, a spawn or a log.

## Not verified live

The live proof is item 4 of `.planning/phases/90.2-steam-launch-mac-steam-adoption-and-the-router/90.2-GAP-HUMAN-UAT.md`, to re-run on the next signed gap build. The rule assumes argv[0] of the Paradox processes is an absolute path under the root, which was never captured live.

## Self-Check: PASSED

- watch.rs, direct.rs, launch_handoff.rs and the completed todo exist; the pending todo is gone.
- Commits 614f14e2d, ad2701c50, a8a5165df exist on main.
