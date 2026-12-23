---
phase: quick-261223-nv7
plan: 01
status: complete
completed: 2026-12-23
commits: [d8bef8ec52, e7293549b8, b8254651b2]
---

# Quick 261223-nv7: the 91.2 review ledger is settled

24 fixed (6 of them earlier), 5 skipped (their TypeScript is deleted, or the floor was re-measured), 0 open.

- WR-03: the save-path discard takes legendary's own lock (`installed.json.lock`) and leaves the file alone when it is held. The lock
  was checked against Python's `fcntl.flock` on macOS; the Windows half rests on reading both sides, not on a run.
- WR-04: no emptying refresh before the forced read. WR-05: only the call that made the activity record finishes it.
- WR-06: overlay runs end after 120 s of silence, except install and remove; a launch then goes on without the overlay.
- WR-33: the version probe has 20 s. IN-03: `rust-version` 1.89 for the shell and `gamelib-legendary`, and the lints that turned on.
- IN-62: the copied helpers are shared; the golden rigs keep their own context builders.

## Verified
- `gamelib-legendary`, `gamelib-launch`, `gamelib-testutil` and `gamelib-legendary-cli`: all ok. The WR-04 and WR-06 tests fail on the old behaviour.
- jest catalogue, workflow and port gates; planning gates; prettier; fmt.

## Red on main too, not from this task
- `gamelib-shell`: 2142 passed, 3 failed: `a_steam_cancel_delete_answers_what_the_delete_function_answered`,
  `the_installed_context_carries_the_funnel_shell_over_the_shells_own_functions`, `shell_source_files_names_every_shell_module_file`.
- jest `shellLogCategoryOnly` (`game_control_native.rs`).
- Clippy ratchet: `erasing_op` (`macos_launch_url.rs`) and `dead_code` (`wake_lock_start`).

## Not verified
- Linux and Windows, and nothing was tried in the running app.
