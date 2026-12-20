---
phase: quick-261220-gss
plan: 01
status: complete
subsystem: legendary library reads, GamePage
tags: [legendary, single-flight, game-page]
requires: []
provides:
  - single flight for get_install_info keyed by (app_name, install_platform)
  - one getInstallInfo ask per title and platform per game page open
key-files:
  created:
    - src/frontend/screens/Game/GamePage/__tests__/gamePageInstallInfoOnce.test.tsx
  modified:
    - src-tauri/crates/gamelib-legendary/src/ctx.rs
    - src-tauri/crates/gamelib-legendary/src/library.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_library_runner.rs
    - src-tauri/crates/gamelib-legendary/tests/idle_bound.rs
    - src/frontend/screens/Game/GamePage/index.tsx
key-decisions:
  - "Bounds are not part of the single-flight key; a caller that joins takes the leader's bounds"
  - "The leader runs inline in its caller's future; no task, thread or timer, so no new shutdown registrant"
requirements-completed: [todo-2026-12-11-legendary-info-runs-duplicated-per-game-page]
commits: 5
plan_head_before: 3a2b93819c
plan_head_after: c8d9b33a9e
completed: 2026-12-20
---

# Quick 261220-gss: one `legendary info` ask per title and platform

Overlapping `get_install_info` calls for one app name and platform now share one cache check, one Epic status check,
one run and one answer. An open game page asks once per title and platform, not once per `gameInfo` or library change.

## Commits

- `c854905901` test: expect concurrent legendary info asks to share one run
- `a6f69de72f` fix: single flight for get_install_info per app and platform
- `c3d07fc813` test: cover the runner-level join below the single flight
- `1990b4f88b` test: expect one install-info ask per game page open
- `c8d9b33a9e` fix: ask for install info once per title and platform on a game page

## RED outcomes (before the source change)

- Rust Test A: 3 runner calls, expected 1.
- Rust Test C: as planned it PASSED before the fix, because both callers ran their own run. It was strengthened to
  assert that the second caller had joined (`calls() == 1` before the drop); it then failed with 2.
- Rust Test B: passed (control).
- Renderer Test 1: `getInstallInfo` called 4 times for one page open, expected 1. Tests 2 and 3 passed (controls).

## Verification

- `cargo test -p gamelib-legendary --features harness`: no failures (idle_bound 10/10).
- clippy 1.99.1: no finding in the touched files. rustfmt clean.
- `cargo check -p gamelib-shell`: finished without error.
- library.rs task/thread spawn count unchanged at 1.
- Jest, the new suite plus gamePageLibraryRefetch and gamePageGate: 23/23.
- `pnpm codecheck` clean; prettier clean on both TSX paths.
- Cargo target dir was `GameLib-batch-target` (executor brief), not the plan's `GameLib-gate-target`.

## Deviations from Plan

**1. [Rule 1 - test] Test C did not fail before the fix.** Added the join assertion described above (`c854905901`).

**2. [Rule 1 - test] Two TS2532 errors in the new renderer test.** Optional chaining on the recorded call, fixed
before `c8d9b33a9e`; that test file was therefore touched by both the test and the fix commit.

## Left undone

- Live confirmation (one `Getting more details` line per page open in `gamelib.log`) can ride the next live gate.
- The todo file was not moved, per the executor brief.

## Self-Check: PASSED

The created test file exists, and all five commits are ancestors of HEAD.
