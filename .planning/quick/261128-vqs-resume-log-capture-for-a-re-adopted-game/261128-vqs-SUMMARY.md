---
phase: quick-261128-vqs
plan: 01
subsystem: launch
tags: [rust, gamelib-launch, readopt, capture, launch-record]
requires:
  - phase: quick-261128-t6t
    provides: capture_files_of_launch, launch_file_stem, discard_capture (capture files removed once their game is over)
  - phase: 88.3
    provides: the launch record, the funnel sessions, re-adoption (D-08 to D-10, D-29, D-31)
provides:
  - captureOffset in the launch record (RECORD_VERSION 2, reads version 1)
  - a re-adopted game's per-game log resumes from its capture file (RE_ADOPTED_RESUMED_LINE), drained before the file's removal
  - capture::open_resumable / resumable_capture (the writer's checks, six refusal words) and tail_file with offset reports
  - record::CaptureOffsetKeeper (first advance at once, then at most every 5 s, flush on shutdown)
  - one record write lock held by every rewrite of a session's kept record
affects: [88.3 re-adoption, launch record format, per-game launch log]
tech-stack:
  added: []
  patterns:
    - "an offset reported by the tail on its own loop, written by a keeper with a pure, clock-injected decision"
    - "re-adoption reads a capture file only through the checks its writer applies, on the one opened handle"
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-launch/src/game/record.rs
    - src-tauri/crates/gamelib-launch/src/game/capture.rs
    - src-tauri/crates/gamelib-launch/src/game/readopt.rs
    - src-tauri/crates/gamelib-launch/src/funnel/session.rs
    - src-tauri/crates/gamelib-launch/src/funnel/log.rs
    - src-tauri/crates/gamelib-launch/src/runner/stream.rs
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-launch/src/runner/wine_command.rs
    - src-tauri/crates/gamelib-launch/tests/readopt.rs
    - src-tauri/crates/gamelib-launch/tests/stub_game.rs
    - src-tauri/src/launch_dispatch.rs
    - .planning/todos/completed/2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file.md
key-decisions:
  - "capture_offset is Option<u64>; None (log off, or a version-1 record) is not 0 and takes the D-09 fallback, so an upgrade never repeats what was already logged"
  - "RECORD_VERSION 2 reading 1: an older version-1-only build leaves a v2 record in place as a newer build's instead of deleting it as undecodable"
  - "the resumed tail runs inside the exit watch's own future (joined with wait_for_end), so no new task, timer or registrant"
  - "a resumed tail stopped by the shutdown token does not drain; it flushes the offset it reached and leaves record and file"
  - "one record write lock (write lock before sessions lock, never with a handle lock) closes the keeper-versus-quit-kill race that would lose the owed after-script (D-31)"
patterns-established:
  - "keeper decision as a pure method over an injected Instant"
requirements-completed: ["quick:261128-vqs", "todo:2026-11-27-resume-log-capture-for-a-re-adopted-game-from-its-capture-file"]
duration: n/a
completed: 2026-11-28
status: complete
commits: 3
plan_head_before: 1435f0ed624325523c868329dee918805de6efbd
plan_head_after: ba6a97c1899c0d3a61a93a584841326b54fa2474
actuals:
  tokens: 60000
  tasks: 3
  commits: 3
---

# Phase quick-261128-vqs Plan 01: Resume log capture for a re-adopted game Summary

**A re-adopted game's per-game log carries on from the byte offset the crashed GameLib had reached: the record keeps a `captureOffset` (record version 2), the exit watch tails the capture file from it through the file's own writer checks, and the tail drains before the file is removed.**

## Tasks

| Task | Name | Commit |
| ---- | ---- | ------ |
| 1 (tracer) | A re-adopted game's log resumes from its record's offset, through the capture file's checks | 40898a6f0 |
| 2 | The live tailer keeps the record's offset current at a bounded cadence | fd4c2098e |
| 3 | A resumed tail keeps its record current and leaves its offset on shutdown; close the todo | ba6a97c18 |

## What was built

- **Record.** `LaunchRecord.capture_offset: Option<u64>`, `RECORD_VERSION` 2, `OLDEST_RECORD_VERSION` 1. A version-1 record reads as a version-2 one with no offset.
- **Checks.** `capture::open_resumable` mirrors `read_record`: `symlink_metadata` regular-file check, `O_NOFOLLOW` open on unix, then on the opened handle a regular file owned by the current user at mode 0600, at least the offset long. `resumable_capture` demands exactly one candidate file of the launch. Six refusal words: `missing`, `ambiguous`, `not-regular`, `insecure`, `short`, `io`.
- **Resume.** `readopt::adopt` decides the resume before writing its line (`RE_ADOPTED_RESUMED_LINE`, or the unchanged `RE_ADOPTED_LINE` plus one `gamelib.log` line `Game output of a re-adopted launch not resumed (<word>)`). `watch` joins the tail with `wait_for_end`; the file is removed only after the tail drained; the shutdown token stops it at once with no drain and flushes the offset it reached.
- **Live offsets.** `record_game_spawn` records `Some(0)` only when the run writes, unsanitized, to the game's own launch log (`launch_log_target` + `LogTargets::writes_to`). `CaptureOffsetKeeper` writes the first advance at once, then at most once per 5 s, flushes on `Ended::Shutdown` in both game arms, and goes quiet after a failed write.
- **Write lock.** `LaunchSessions::lock_record_writes` is held across snapshot and write by `refresh_members`, `mark_quit_killed` and the keeper.
- **Todo.** Moved to `completed/` with its Resolution.

## Verification (actual results)

- `cargo test -p gamelib-launch`: all 26 test result lines ok, exit 0 (lib 184 passed; readopt 31; stub_game 18 at Task 2 and unchanged after).
- THE TRACER `a_re_adopted_game_resumes_its_capture_from_the_recorded_offset`: passes. The Task 1 `resume` filter reported 5 passed (the tracer plus swapped, 0644, short and ambiguous fallbacks); the `version` filter reported 2 passed.
- The real crash `force_quit_survival_then_re_adopt`: the record reached `captureOffset` above 0 before the shell was SIGKILLed, the re-adopted game's log lines were exactly `[(RE_ADOPTED_RESUMED_LINE, false)]`, the observer was not fed, and the raw entries before the final end marker started with the capture's bytes from the recorded offset on.
- `cargo fmt --check`, host `cargo clippy --all-targets -D warnings`, and `cargo clippy --all-targets --target x86_64-pc-windows-gnu -D warnings`: clean.
- `git diff --quiet -- src-tauri/Cargo.lock`: exit 0 (no crate entered or left).
- `pnpm -s planning-gates`: 12/12 passed. Greps: `RECORD_VERSION: u32 = 2` 1, `pub capture_offset` 1, `O_NOFOLLOW` 2, `RE_ADOPTED_LINE` text 1, `not resumed (` 1, `CaptureOffsetKeeper` in call_runner/wine_command/readopt 1/1/2, `lock_record_writes()` 3, `launch_log_target` 1, `owns the idea of resuming` 0.
- Prettier: vacuous for every path written (`.rs` has no inferred parser, `.planning` is ignored), omitted as the plan says.
- `graphify update .` run.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `LaunchRecord` literal in `src-tauri/src/launch_dispatch.rs`**
- **Found during:** Task 1
- **Issue:** The shell crate's test module builds a `LaunchRecord` literal; the new field made it fail to compile. The file is not in the plan's `files_modified`.
- **Fix:** added `capture_offset: None` there. One line.
- **Files modified:** `src-tauri/src/launch_dispatch.rs`
- **Commit:** 40898a6f0

**2. [Rule 3 - Blocking] `Option::is_none_or` is newer than the crate's MSRV**
- **Found during:** Task 2 (clippy `incompatible_msrv` under `-D warnings`)
- **Fix:** the keeper's due check is a plain `match`.
- **Files modified:** `src-tauri/crates/gamelib-launch/src/game/record.rs`
- **Commit:** fd4c2098e

The `RED` runs were compile failures or assertion failures before the implementation in Tasks 1 and 3 (Task 3's two tests were run red with the expected timeouts before `watch` changed); Task 2's tests were written together with the implementation and passed on the first run.

## Authentication gates

None.

## Known Stubs

None.

## Threat Flags

None. The new surface (reading a capture file at re-adoption) is the plan's T-261128-vqs-01, mitigated and tested.

## Notes for the verifier

- A tail's offset can be a little ahead of what the log writer's bounded channel had put on disk when a SIGKILL lands (unchanged from before; documented in the todo's Resolution).
- The shell crate's own test build (`launch_dispatch.rs`) was checked with `cargo check -p gamelib-shell --bin gamelib-shell --tests`: compiled, exit 0 (the two warnings it prints are in code this plan did not touch).

## Self-Check: PASSED

- Commits 40898a6f0, fd4c2098e and ba6a97c18 are ancestors of HEAD.
- All files listed under key-files exist.
