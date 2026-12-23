---
phase: quick-261224-e7i
plan: 01
status: complete
subsystem: steambridge
tags: [steam, bridge, notices, wine]
requirements-completed: [TODO-2026-12-18-deliberate-quick-quit-reads-as-a-failed-start]
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/raise.rs
    - src-tauri/crates/gamelib-steambridge/src/session/registry.rs
    - src-tauri/crates/gamelib-steambridge/src/session/effects.rs
    - src-tauri/crates/gamelib-steambridge/src/session/reactions.rs
    - src-tauri/crates/gamelib-steambridge/src/session/monitor.rs
    - src-tauri/crates/gamelib-steambridge/src/session/ports.rs
    - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
    - src-tauri/crates/gamelib-steambridge/src/overlay/policy.rs
    - src-tauri/crates/gamelib-steambridge/src/prod.rs
    - src-tauri/src/steambridge_dispatch.rs
decisions:
  - "A quick end is reported only when the run looks failed: Wine logged a crash, or no window was ever raised"
  - "With no evidence recorded the verdict is the recorded rule, so no golden fixture changes"
metrics:
  duration: 16min
  completed: 2026-12-24
actuals:
  tokens: 22000
  tasks: 3
  commits: 4
commits: 4
plan_head_before: 1575d4011588d7ef3d300386ef4ddec98cab7d28
plan_head_after: 367733ad5b805d84ad76ef533cc2c3aacd81f8cf
---

# Quick 261224-e7i: Quick quits read as failed starts Summary

The two bridge notices no longer judge by run length alone: they also read whether the game ever put a window on
screen and whether Wine printed its own crash line.

## Commits

| Task | Commit     | Subject                                                                              |
| ---- | ---------- | ------------------------------------------------------------------------------------ |
| 1    | 1bd52597dc | fix: a game that showed its window is not reported as needing Steam                  |
| 2    | 71e06d32a5 | fix: the overlay notice reads the run evidence, and the wrapper's code is logged     |
| 3    | 9bb5512535 | fix: a crash Wine reports is still reported after the window appeared                |
| 3    | 367733ad5b | docs: close the quick-quit-reads-as-a-failed-start todo                              |

## Verification

All on this worktree's own target dir.

| Check                                                        | Result                                  |
| ------------------------------------------------------------ | --------------------------------------- |
| `gamelib-steambridge` full (`--no-fail-fast`)                | 1831 passed, 0 failed, 1 ignored        |
| `gamelib-launch` full                                        | 604 passed, 0 failed                    |
| shell `steambridge_dispatch`                                 | 87 passed, 0 failed                     |
| clippy 1.99.1, both crates, all targets, `-D warnings`       | exit 0                                  |
| clippy 1.99.1, shell bin with tests (extra)                  | exit 0                                  |
| `cargo fmt --check` and `rustfmt --check`                    | exit 0                                  |
| `note_window_seen` / `note_crash_logged` uses in `src/`      | 7 / 4 (need 2 or more)                  |
| `superseded session exited (code` count in `effects.rs`      | 1                                       |
| `pnpm planning-gates`                                        | 12/12                                   |
| golden fixtures and `Cargo.lock` against merge-base          | unchanged                               |

No test failed outside the intended RED runs, so nothing needed confirming on the base commit.

TDD: Tasks 1 and 2 were seen failing for the intended reason before the behaviour change. Task 3's tests were written
together with its code; disabling `note_crash_logged` afterwards made both crash rig tests fail, then it was restored.
There are no separate `test(...)` commits (one commit per task).

## Deviations from Plan

1. **[Rule 3 - Blocking] Shell crate needed more than the three build steps.** Its build script failed on
   `../build/bin/x64/win32/GalaxyCommunication.exe` not existing. The git-ignored helper binaries
   (`EpicGamesLauncher.exe`, `GalaxyCommunication.exe`, and `arm64/darwin`) were copied from the main checkout into this
   worktree's ignored `public/bin` / `build/bin`. Nothing tracked changed. Worth adding to the plan precondition.
2. Small shape choices: `effects.rs` computes `early_without_steam_ms` once and derives the report flag from it;
   `prod.rs` shares a `without_controls` helper between the shim forwarder and the crash scanner.
3. The commit trailer is `Claude Opus 5.6`, as the dispatch prompt required. The harness attribution reminder named
   `Claude Sonnet 5.6`, the model that ran this.

## Known Stubs

None.

## Live checks owed (not done)

Restart `pnpm tauri:dev`, then: quit an overlay game (1284190) from its own menu within 30 s and see no notice; quit a
without-Steam game within 15 s and see no notice; read the wrapper's code from the
`superseded session exited (code ...)` line. The six remaining limits are in the closed todo's Resolution section.

`graphify-out/` is absent in this worktree, so `graphify update .` is left to the orchestrator after the merge.

## Self-Check: PASSED

The four commits are ancestors of HEAD, the completed todo exists and the pending one is gone.
