---
phase: quick-261129-adw
plan: 01
subsystem: launch
tags: [rust, gamelib-launch, shlex, wrappers, gamescope, prepareLaunch]
status: complete
commits: 4
plan_head_before: 3477e3502c2c483348bf5207d0a1b64f071cff93
plan_head_after: 3fa0b78d389c4cb490e35005203b8fda0fce15d5
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/builders/wrappers.rs
    - src-tauri/crates/gamelib-launch/src/builders/gamescope.rs
    - src-tauri/crates/gamelib-launch/src/prepare/launch.rs
    - src-tauri/crates/gamelib-launch/src/lib.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/deltas.json
    - src/backend/storeManagers/storeManagerCommon/games.ts
    - .planning/todos/completed/2026-11-25-wrapper-args-unbalanced-quote-throws-out-of-setup-wrappers.md
decisions:
  - Fail the launch naming the setting, not skip-and-warn
---

# Phase quick-261129-adw Plan 01: Wrapper args / gamescope options that do not split Summary

An unterminated quote or lone trailing backslash in a wrapper command's Arguments, or in Gamescope's Additional Options,
now refuses the launch with a fixed message naming the setting (and, for wrappers, the 1-based row), instead of shlex's raw
`Got EOF while in a quoted string`.

## Commits

| Task | Commit | Description |
| ---- | ------ | ----------- |
| 1 | `335152a7c` | `UnreadableSetting`, `check_wrapper_options`, prepareLaunch wrapper refusal on every platform, named `launch_setup_wrappers` rejection, 3 builders deltas |
| 2 | `ad2a04dda` | gamescope options error answered as a refusal reply, 6 gamescope deltas |
| 3 | `93922e677` | sideload `launchGame` reads the prepare refusal before `prepareWineLaunch` / `setupWrappers` |
| 3 | `3fa0b78d3` | todo moved to completed/ with its Resolution |

## Verification (Windows host)

- `cargo test -p gamelib-launch` (whole crate): 0 failed. lib 185 passed; `golden_builders` 5 passed with all 9 deltas
  used; `funnel` 18, `readopt` 18, `golden_*` others all green.
- `cargo test -p gamelib-shell launch_dispatch` (the consumer of `launch_setup_wrappers`): 66 passed.
- `cargo fmt --check` and `cargo clippy -p gamelib-launch --all-targets -- -D warnings`: clean.
- `pnpm codecheck`: clean. Prettier clean, eslint 0 errors (4 pre-existing warnings) on `games.ts`.
- jest `managerOverlayCensus` and `engineWineShimSchedule`: pass. `runnerLaunchClass` has 1 failure that is
  Windows-only and pre-existing: the census keys come back as `gog\\games.ts` instead of `gog/games.ts`, while every
  count (1, 1, 1, 2) matches. It is unrelated to the edit, which moved a block and added no `launchGame` call site.

## Owed to CI or live checks

- `golden_launch` (prepare_launch, 582 cases) and `stub_gamescope` are POSIX-gated and run nothing on Windows. Plan
  expects `golden_launch` to replay unchanged on Linux (no case carried `wrapperOptions` or bad `additionalOptions`);
  that is unconfirmed until Linux CI runs.
- A live check of the "Launch aborted" dialog for each manager (legendary, gog, nile, sideload) with a bad wrapper
  argument was not done.

## Deviations from Plan

**1. [Rule 1 - Test] The new `launch_prepare` dispatch test cannot assert the typed text is absent from the whole reply.**
- **Issue:** the plan asked that `secret-arg` and `/home/someone` appear nowhere in the reply, but the reply's `log`
  carries the existing "Game Settings:" line, which prints the settings (wrapperOptions included) by design.
- **Fix:** the test asserts the absence on `failureReason` (the new text) only, with a comment saying why.
- **Files:** `src-tauri/crates/gamelib-launch/src/lib.rs`
- **Commit:** `335152a7c`

Otherwise the plan was executed as written.

## Known Stubs

None.

## Threat Flags

None. T-adw-01 held: the messages interpolate only a row number and a fixed phrase, with tests asserting the typed
text and exe path are absent.

## Self-Check: PASSED

Commits `335152a7c`, `ad2a04dda`, `93922e677`, `3fa0b78d3` exist; the todo is in completed/ and gone from pending/.
