---
phase: quick-261204-5kx
plan: 01
subsystem: launch
status: complete
tags: [rust, gamelib-launch, spawnAsync, runWineCommand, sidecar, reply-size]
requires: []
provides:
  - "ByteWindow::reply_text: the longest tail whose JSON-escaped form fits the cap"
  - "spawnAsync and runWineCommand replies bounded under the sidecar's 10 MiB MAX_LINE_LENGTH"
affects:
  - src-tauri/crates/gamelib-launch (spawn_async, wine_command, stream)
  - golden/spawn_async and golden/wine_launch result-window-byte-tail deltas
tech-stack:
  added: []
  patterns:
    - "bound a serialised reply by each stream's JSON-escaped length, not by shrinking the raw window"
    - "test oracle measures with serde_json itself, never a hand-written escape table"
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-launch/src/runner/stream.rs
    - src-tauri/crates/gamelib-launch/src/runner/spawn_async.rs
    - src-tauri/crates/gamelib-launch/src/runner/wine_command.rs
    - src-tauri/crates/gamelib-launch/src/lib.rs
    - src-tauri/crates/gamelib-launch/tests/window_oracle/mod.rs
    - src-tauri/crates/gamelib-launch/tests/golden_spawn_async.rs
    - src-tauri/crates/gamelib-launch/tests/golden_wine_launch.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/spawn_async/deltas.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/wine_launch/deltas.json
    - src/backend/spawnAsync.ts
    - src/backend/launchrust/runner.ts
    - .planning/todos/completed/2026-11-29-spawn-async-and-wine-command-results-count-chunks-not-bytes.md (moved from pending/)
decisions:
  - "Bound the serialised reply (escaped length <= 4 MiB per stream) rather than shrink the window to 512 KiB, because processListing parses the whole ps listing"
  - "Removed window_oracle::trimmed and recorded_trimmed: no caller, and they would silently inherit a rule callRunner does not use"
metrics:
  duration: "about 45 min"
  completed: 2026-12-04
  tasks: 3
  files: 13
actuals:
  tokens: 12650
  tasks: 3
  commits: 4
plan_head_before: 272e6816d5240cfb7c54011b3bb057e3d8fd969b
plan_head_after: 96b4438bbc4fa5ff5a03a0d3ef7a8b50292d4d67
---

# Phase quick-261204-5kx Plan 01: spawnAsync and runWineCommand reply size Summary

Each spawnAsync and runWineCommand stream now answers the longest tail whose serde_json-escaped form is at most 4 MiB
(`ByteWindow::reply_text`), so two windows of control bytes reply in about 8 MiB instead of about 48 MiB and always fit
the sidecar's 10 MiB line; text with nothing to escape answers exactly as before.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 | `5de9bff43` | fix(quick-261204-5kx): the spawnAsync reply fits the sidecar's 10 MiB line |
| 2 | `650988bff` | fix(quick-261204-5kx): the runWineCommand reply fits the sidecar's 10 MiB line |
| 3 | `19372ae00` | docs(quick-261204-5kx): the spawnAsync and wine command channel docs name the reply bound |
| 3 | `96b4438bb` | docs(quick-261204-5kx): close the spawnAsync and runWineCommand reply-size todo |

## Test results (Windows, `-j 2`)

| Check | Before (step 0) | After |
| ----- | --------------- | ----- |
| `--lib -- runner::stream:: runner::spawn_async:: runner::wine_command::` | 14 passed | 18 passed, 0 failed |
| `--test golden_spawn_async` | 5 passed | 6 passed, 0 failed (pin of 4 unchanged) |
| `--test golden_wine_launch` | 15 passed | 15 passed, 0 failed (pin of 1 unchanged) |
| whole crate `--no-fail-fast` | 419 passed | 424 passed, 0 failed (419 + 5) |
| `cargo fmt -p gamelib-launch --check` | exit 0 | exit 0 |
| `cargo +1.99.1 clippy --all-targets` | 0 gamelib-launch warnings | exit 0, 0 warnings |
| `npx prettier --check` spawnAsync.ts runner.ts | n/a | All matched files use Prettier code style |
| grep / node gates (reply_text lines 2 + 2, 261204-5kx markers, deltas keys, 4 commits, TS diff comment-only = 0) | n/a | all as expected |

RED evidence:
- Task 1: `an_escape_heavy_run_answers_the_oracle_tail_in_one_sidecar_reply` failed at `golden_spawn_async.rs:474`,
  `left: 4194304, right: 699050` (Run A's stderr), the other 5 golden tests passing.
- Task 2: `a_wine_answer_of_two_full_windows_of_control_bytes_fits_one_sidecar_reply` failed at `wine_command.rs:665`,
  `left: 4194304, right: 699050`.

## Deviations from Plan

1. **Task 2 RED line.** The plan expected the wine test to fail on the under-10-MiB assertion; it failed one line
   earlier, on the 699,050-byte length assertion, for the same cause (`Shared::answer` still read `.text()`). The
   under-10-MiB assertion and the pre-fix-does-not-fit assertion both hold after GREEN.
2. **Run A's stdout has no LF.** The plan says "plain ASCII lines" and expects stdout exactly `WINDOW_BYTES` long. Under
   the rule an LF costs two, so line-terminated text cannot answer exactly 4 MiB. Run A's stdout is space-separated plain
   ASCII (nothing to escape), which keeps the exact-4-MiB assertion; LF, quotes and backslashes are covered by Run B and
   the stream.rs unit tests.
3. **Nuance on the "plain text answers exactly as before" truth (flag for the reviewer).** It holds exactly for text with
   nothing serde_json escapes. Text with LFs (a `ps` listing) is unchanged while its escaped form is within 4 MiB; past
   that it keeps slightly less than before (a listing of about 100-byte lines loses about 1% of the 4 MiB, from the
   front). This follows from the plan's own rule (LF costs two, as its delta text says); recorded in the todo's
   Resolution. No code change was made for it.
4. **Whole-crate run collision (not a code issue).** One foreground whole-crate run exited 101 with no `test result`
   lines because it overlapped a background cargo run of the same crate (Windows file lock). The clean rerun is
   424 passed, 0 failed.
5. **Protected-branch assertion.** Commits were made on `main`, as the batch orchestrator directed (isolation: none).

## Known Stubs

None.

## Threat Flags

None. No new endpoint, spawn, task, timer or exit work (the Rust shutdown contract is not engaged). T-261204-5kx-01 and
-02 are mitigated as the threat model asked (reply-size tests in both runners measure the envelope; the cut is only at
`char_indices` boundaries; the cost table is checked against serde_json for every ASCII character plus four non-ASCII).

## Notes for the orchestrator

- `graphify update .` was started in the background at the end; its result is reported in the hand-off message.
- STATE.md, ROADMAP.md and BATCH.json were not touched, per the batch constraints.
- No file of the `error_handler` slice (261204-5ky) changed; under `tests/fixtures/golden/`, only the two `deltas.json`.

## Self-Check: PASSED

- All 13 modified paths exist at HEAD (the pending todo path is gone, the completed one present).
- Commits `5de9bff43`, `650988bff`, `19372ae00`, `96b4438bb` are in `git log`.
