---
created: 2026-12-24
title: Five Rust tests fail on the Windows CI leg in move_install and golden_files
area: testing
severity: major
platform: windows
ready: code
files:
  - src-tauri/crates/gamelib-launch/src/move_install.rs
  - src-tauri/crates/gamelib-app/tests/golden_files.rs
---

## Problem

Failed in `rust-test.yml` run 51430043928 (2026-12-23, main at `8d15a868ca`), and neither file has changed since. They are not in
`99-CI-LOG.md`. The run was cut short, so later crates may hold more.

- `gamelib-launch`, `move_install::tests`:
  - `the_record_is_written_before_the_first_file_and_cleared_only_when_the_move_completes`,
    `a_second_move_to_another_folder_keeps_the_first_attempts_record` and
    `a_move_from_the_new_folder_into_the_other_leftover_resumes`: OS error 123 (invalid file name) at line 2946, where the scripted
    mover creates the folder named by the last argument.
  - `the_fallback_fills_a_folder_it_may_merge_into_and_never_hands_mv_an_existing_one`: answers "a folder or file with its name
    already exists at the destination" instead of `Done` (line 2560).
- `gamelib-app`, `golden_files`: `every_files_golden_replays`, case `classify-posix-bundle-directory`, answers `shape` instead of
  `reveal`.

## Solution

The cause is not known. First find out whether each is a test that runs the unix path on Windows or a real Windows defect:
the refused merge in `the_fallback_fills_a_folder...` is worth checking against `move_install`'s Windows path before calling it a
test problem.

## Resolution (2026-12-24)

All five were faults in the tests, not Windows defects (99-26, `1d06e09903` and `54e2f054c4`). Three move tests ran the unix mover over
`C:\` paths and now run the host's own. `the_fallback_fills_a_folder...` tests the `mv` fallback, which Windows never runs (it moves
with robocopy, which merges), so it is unix only. The files case read a Windows temp path as a posix one. The Windows leg of run
51460277477 (`f28bf5b26c`) passed whole. They are now in `99-CI-LOG.md`, Rounds 2 and 3.
