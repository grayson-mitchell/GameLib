---
phase: quick-261223-gus
plan: 01
subsystem: shell (src-tauri)
tags: [move, uninstall, concurrency, in-flight, 98.2-IN-01]
requires: []
provides:
  - "GamesInFlight: one process-wide per-game set shared by move and uninstall"
  - "moveInstall:busy / uninstall:busy refusals"
affects: [src-tauri/src/move_native.rs, src-tauri/src/uninstall_native.rs]
tech-stack:
  added: []
  patterns: ["RAII claim moved into the plain-thread closure beside the Shutdown registrant"]
key-files:
  created: [src-tauri/src/game_in_flight.rs]
  modified: [src-tauri/src/main.rs, src-tauri/src/move_native.rs, src-tauri/src/uninstall_native.rs]
decisions:
  - "Key the set on (runner.as_str(), app_name) because Runner is not Hash; no derive added to gamelib-app"
  - "The claim is taken before the settings barrier and the registrant, so a refused operation never registers"
status: complete
commits: 2
plan_head_before: 347c95d69dce191a85dde40903d14ca3713bbdea
plan_head_after: e219288bbb3e0a7f75c2ef7a37d69c75fdf225a3
actuals:
  tokens: 20000
  tasks: 2
  commits: 2
metrics:
  completed: 2026-12-23
---

# Phase quick-261223-gus Plan 01: Refuse a second move or uninstall of one game Summary

A shell-wide `GamesInFlight` set (keyed runner plus app name) makes a second move or uninstall of a game that already has one running answer `moveInstall:busy` or `uninstall:busy` and do nothing; the claim is an RAII guard held on the plain thread beside the registrant.

## Commits

- `d36ec6913a` Task 1: `game_in_flight.rs` (set, `GameClaim`, `global()`, 4 unit tests), `mod` line in `main.rs`, `move_with` claims first, 2 new move tests plus an extended shutdown test.
- `e219288bbb` Task 2: `uninstall_with` claims after the `BAD_APP_NAME` check; the uninstall test rig is `pub(crate)` with a one-shot store-op hook; 2 new uninstall tests, 1 cross move/uninstall test, extended shutdown test.

## Verification

- `cargo test --bin gamelib-shell -- game_in_flight move_native uninstall_native`: 33 passed, 0 failed (4 game_in_flight, 13 move_native, 16 uninstall_native). Task 1 alone: 16 passed.
- RED shown for both tasks before the claim: Task 1 (second g1 move ran, `gog_move_install` called twice), Task 2 (with the uninstall claim neutralised, the second uninstall test and the cross test failed; 31 passed, 2 failed). The Task 2 claim was written alongside its tests, then neutralised once to prove RED and restored.
- `rustfmt --check --edition 2021` over the four files: clean.
- `clippy -p gamelib-shell --all-targets -D warnings`: only the two expected pre-existing errors (`src/wake_lock.rs:203`, `src/single_instance/macos_launch_url.rs:200`); nothing in this plan's files.
- Gate greps: BUSY consts, `GamesInFlight::global()`, `let _held = (registrant, claim);`, registrant consts all 1 per file; `pub(crate) mod tests {` 1.
- `git log --name-only --grep=quick-261223-gus 347c95d69d..HEAD` lists only the four plan files.

## Deviations from Plan

**1. [Rule 3 - Blocking] Worktree build prep.** `cargo test` failed in the build script (missing sidecar binary, then `../build/...` resources). Fixed with untracked, gitignored prep only: copied `src-tauri/binaries/gamelib-sidecar-aarch64-apple-darwin` from the main checkout and symlinked `build` to the main checkout's `build/`. Neither is committed.

**2. Task 2 TDD order.** The uninstall claim was added in the same edit as the tests rather than strictly after a RED run; RED was verified afterwards by temporarily swapping in a throwaway set, then restoring.

Otherwise none; plan executed as written.

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path or file access; the claim is in-memory.

## Not run

Prettier (no `.rs` parser, per the plan; the pre-commit hook skipped it because node_modules is absent in the worktree). No live app test; the shell tests cover the bodies over the recording rigs.

## Self-Check: PASSED

- FOUND: src-tauri/src/game_in_flight.rs
- FOUND commits d36ec6913a and e219288bbb (ancestors of HEAD)
