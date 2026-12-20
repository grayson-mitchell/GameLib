---
phase: quick-261220-gsq
plan: 01
status: complete
subsystem: downloads
tags: [legendary, cancel-delete, resume-file]
provides:
  - 'gamelib_legendary::disk::resume::{resume_file, remove_resume_file}'
  - 'HostStores::legendary_paths and ShellHost::remove_legendary_resume'
key-files:
  created:
    - src-tauri/crates/gamelib-legendary/src/disk/resume.rs
  modified:
    - src-tauri/crates/gamelib-legendary/src/disk/mod.rs
    - src-tauri/src/downloads_host.rs
key-decisions:
  - 'The resume file is deleted only when the install folder delete answered Outcome::Removed, and after it'
completed: 2026-12-20
actuals:
  tasks: 2
  commits: 3
commits: 3
plan_head_before: 789e394129
plan_head_after: 1c769c6d1d
---

# Quick 261220-gsq: cancel-with-delete removes legendary's resume file

A cancelled Epic install whose folder the guarded delete removed now also loses `<legendary config>/tmp/<appName>.resume`
in the same step. Refused deletes, updates, other runners and installs with no folder name keep it.

## Commits

| Hash       | Message                                                                                 |
| ---------- | --------------------------------------------------------------------------------------- |
| b6e4411006 | test: expect a legendary cancel-delete to remove its resume file (RED)                  |
| 1287544ad6 | fix: delete legendary's resume file when a cancel-delete removes the install folder     |
| 1c769c6d1d | test: keep the resume file when a cancel-delete deletes nothing, refuse unsafe app names |

## Verification

- `gamelib-legendary --lib disk::resume`: 5 passed, 0 failed.
- `gamelib-shell downloads_host::tests::`: 37 passed, 0 failed.
- `cargo fmt -p gamelib-legendary -- --check` and `rustfmt --check` on `downloads_host.rs`: clean.
- `cargo +1.99.1 clippy -p gamelib-legendary -p gamelib-shell --all-targets`: exit 0; 2 warnings, none in touched files.
- `graphify update .` run.

## TDD evidence

- Task 1 RED (against stubs): crate 2 of 3 tests failed on their assertions; the shell test failed on
  `assertion failed: !tmp.join("app.resume").exists()` (33 passed, 1 failed). `check tdd-red-evidence` was not run: it has
  no adapter for Rust's libtest output, so this was judged by reading the failures.
- Task 2's tests passed on first run, as the plan expected (the Task 1 wiring already covers them).

## Deviations from Plan

- The clippy ratchet (`meta/clippyRatchet.cjs`) was not run. The batch brief limits cargo to the changed crates, and the
  ratchet compares workspace-wide totals. Clippy ran on the two changed crates instead (above). CI still runs the ratchet.
- `CARGO_TARGET_DIR` was `GameLib-batch-target` (batch brief), not the plan's `GameLib-gate-target`.
- Task 1 was committed as two commits (test, then fix), following the repo's quick-batch TDD convention.

## Left undone

- The todo `.planning/todos/pending/2026-12-11-legendary-cancel-with-delete-leaves-the-resume-file.md` was not moved
  (batch brief).
- No live check of a real Epic cancel-with-delete.

## Self-Check: PASSED

`resume.rs` exists; commits b6e4411006, 1287544ad6 and 1c769c6d1d are ancestors of HEAD.
