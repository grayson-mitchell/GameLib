---
phase: quick-270102-m2l
plan: 01
status: complete
---

# Fix the failing Rust test workflow on main: summary

Commit `eeef1a164e`. Test and workflow code only; the app is unchanged.

- **Linux:** the runner's disk filled up ("No space left on device"). The workflow builds without debug info now (`CARGO_PROFILE_DEV_DEBUG: '0'`).
- **Windows, tests and clippy:** `head_cloud_notice.rs` did not compile, because its rig is POSIX only. It is `cfg(unix)` now, as the other tests over
  that rig. Behind it, `a_bottle_goes_after_its_real_game_and_manifest_went` failed on a path with both separators.
- **macOS, each run:** the watch tests gave up after 10 real seconds. A watch naps 100 virtual ms at a time, and a nap took about 8 ms there. The limit is
  60 s now, and one test runs 60 virtual seconds instead of 600.
- **macOS, once:** the game ended, and comet was stopped, before the comet stub had noted its pid. The stub game waits for that now (`waitFor`).

## Verified

Windows, `cargo test --workspace` with the workflow's settings: 618 suites pass, none fail, 13.4 GB of build output. Clippy ratchet: pass.
The working tree also held the operator's uncommitted change to `gamelib-steamfiles`.

GitHub, run 53242615021: Linux and macOS pass. Windows compiled and failed one test that the compile error had hidden,
`the_powershell_form_keeps_the_run_open_until_a_handed_off_child_ends`: PowerShell had not started the program after 15 s. It passes on the
operator's machine in about 5.5 s. A slow first start on the runner is the likely cause, not a proved one. That wait has 90 s now, and the test
prints the run's result when PowerShell ends early.

GitHub, run 53261993601 on 1a47ec2859: Linux, Windows and macOS pass. On Windows 634 suites pass, none fail, and that test is among them.
