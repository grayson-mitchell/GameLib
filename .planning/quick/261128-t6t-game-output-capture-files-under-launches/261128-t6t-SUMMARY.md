---
phase: quick-261128-t6t
plan: 01
subsystem: launch
tags: [rust, gamelib-launch, capture, re-adoption, privacy]
status: complete
requires: []
provides:
  - "capture::remove_capture / discard_capture: removal of a game's raw output file once the game is over"
  - "capture::launch_file_stem: one collision-free stem shared by a launch's capture file and record"
  - "capture::capture_files_of_launch: the one map from a record's runner and app name to its capture files"
affects: [gamelib-launch, re-adoption, resume-log-capture todo]
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-launch/src/game/capture.rs
    - src-tauri/crates/gamelib-launch/src/game/record.rs
    - src-tauri/crates/gamelib-launch/src/game/readopt.rs
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-launch/src/runner/wine_command.rs
    - src-tauri/crates/gamelib-launch/Cargo.toml
    - src-tauri/crates/gamelib-launch/tests/stub_game.rs
    - src-tauri/crates/gamelib-launch/tests/readopt.rs
    - .planning/todos/completed/2026-11-27-game-output-capture-files-are-never-removed.md
    - .planning/todos/pending/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md
decisions:
  - "Capture removed only after the tail drained and the game is over (Ended::Finished, spawn failure); never on shutdown, crash or a still-running re-adopted game"
  - "Stem is <label>-<safe tail>-<12 hex of SHA-256 of the whole unsanitized name>; SHA-256, not DefaultHasher, because the boot scan compares a record's path with the one its fields compute"
  - "Record and capture share the stem; LaunchRecord and RECORD_VERSION unchanged"
metrics:
  tasks: 3
  commits: 3
  plan_head_before: b9bdd60349f825010760a0e12e43164361dd5893
  plan_head_after: fb3806388949abce96953888b0058153de341900
actuals:
  tasks: 3
  commits: 3
completed: 2026-11-28
---

# Quick 261128-t6t: game output capture files under launches/

A game's raw output file under `<appFolder>/launches/` is now removed once its tail has drained and the game is over, and the capture file and the launch record no longer share a name with a different game.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 (tracer) | `55944d023` | `remove_capture`/`discard_capture`; `call_runner`'s game arm discards after `Ended::Finished` and on a spawn failure; crash and shutdown-dropped run keep the file |
| 2 | `37bd97629` | `launch_file_stem` (SHA-256 name hash), `capture_files_of_launch`, `record_path` on the same stem, `sha2` moved to `[dependencies]` |
| 3 | `fb3806388` | Wine arm removal; `readopt.rs` removal at the three proved-over points; todo closed; resume todo updated |

## Behaviour

- Removed: drained `Finished` end in both arms (runner and Wine), spawn failure, a `running` record whose game is gone or not ours at boot, a `quitKilled` record at boot, the adopted game's exit watch after `finish_session`.
- Kept: GameLib crash, a run dropped by the shutdown token, a re-adopted game still running, a watch ended by the shutdown token.
- `remove_capture` takes a regular file only. A symlink or folder is refused and untouched. The failure log line is fixed text plus the `io::ErrorKind`.
- No spawn, task, timer or exit work was added; every removal is one synchronous unlink inside an existing run, boot-scan step or exit watch.

## Verification (actual results)

- `cargo test -p gamelib-launch` (whole crate): green, 26 result lines all `ok`, golden replays unchanged. Unit tests 171 passed, `stub_game` 17 passed, `readopt` 21 passed.
- New/changed tests: `a_drained_capture_is_removed_and_only_a_regular_file_is`, `the_launch_file_stem_is_pinned`, `distinct_names_get_distinct_launch_files`, `a_launch_has_one_capture_per_arm`, `a_record_and_its_capture_share_a_stem_and_distinct_names_stay_apart`, `a_game_run_dropped_by_the_shutdown_keeps_its_capture_file`, `an_adopted_game_keeps_its_capture_when_gamelib_closes_first`, plus capture assertions in the launch, SIGKILL, quit-kill, Wine-site, gone, quitKilled, stop and `force_quit_survival_then_re_adopt` tests.
- `cargo fmt --check` clean; `cargo clippy --all-targets -D warnings` clean on host and `x86_64-pc-windows-gnu`.
- `pnpm -s planning-gates`: 12/12 passed.
- `git diff --quiet -- src-tauri/Cargo.lock`: exit 0 (lockfile unchanged).
- Greps: `capture::discard_capture` x2 in `call_runner.rs` and x2 in `wine_command.rs`; `discard_launch_captures` x4 in `readopt.rs`; `<runner>-<app>.out` gone from the resume todo; pinned stem present; `sha2` in `[dependencies]`.
- Prettier checks omitted as the plan specified: every written path is `.rs`/`.toml` (no parser) or under `.planning` (ignored).

## Deviations from Plan

- TDD red step: the Task 2 tests were written in the same edit as the implementation, so a separate red run was not recorded (the Task 2 tests call functions that did not exist before it, so they could not have compiled green earlier). The plan's behavior values were checked against `shasum -a 256` before pinning them.
- Task 1's `a_game_run_dropped_by_the_shutdown_keeps_its_capture_file` passed on first run; the keep behaviour comes from `Ended::Shutdown` returning before the removal, which Task 1's implementation preserves.
- No other deviations. No Rule 1-4 fixes were needed.

## Dev machines: old-name files

Neither `record.rs` nor `capture.rs` exists at tag v0.10, so no shipped build wrote the old names. On a dev machine an old-name `.json` record is removed by the boot scan as misfiled, but an old `<runner>-<name>.out` is not read by the scan and stays. Delete those by hand under `<appFolder>/launches/`.

## Known Stubs

None.

## Threat Flags

None. No new endpoints, auth paths or trust-boundary schema. T-261128-t6t-01 to -06 mitigations are implemented and tested.

## Working-tree note

While this ran, another task was editing the same crate in the shared working tree (uncommitted `runner/call_runner.rs`, `runner/redact.rs`, `tests/fixtures/golden/redaction/vectors.json`, quick 261128-v90). Those edits are not mine and were never staged. The whole-crate test and clippy runs were taken with that tree state present, and passed.

## Self-Check: PASSED

- Commits `55944d023`, `37bd97629`, `fb3806388` are ancestors of HEAD.
- `.planning/todos/completed/2026-11-27-game-output-capture-files-are-never-removed.md` exists with `## Resolution (2026-11-28, quick 261128-t6t)`; the pending copy is gone.
- `git rev-list --count b9bdd6034..HEAD` is 4 (3 task commits plus one commit by the concurrent work); `commits: 3` records this plan's own.
