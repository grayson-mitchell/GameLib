---
phase: quick-261224-eqy
plan: 01
subsystem: sideload-launch
tags: [rust, macos, sideload, launch, kill-tree]
status: complete
requires:
  - gamelib-proc kill_tree (kill_game_tree, terminate_stamped_pids)
provides:
  - gamelib_proc::end_opened_app and probe::pids_running_inside
  - gamelib_launch call_runner_opening_app, register_game_opening, LaunchRecord.opened_app
  - the sideload launch of an Apple system app through /usr/bin/open
affects:
  - sideload launch on macOS
  - every registry kill (only for runs registered with an app bundle)
tech-stack:
  added: []
  patterns:
    - "A run that asks macOS to start an app carries the bundle into its registry entry and launch record; the kill ends it after the tracked tree"
key-files:
  created:
    - src-tauri/crates/gamelib-proc/src/opened_app.rs
    - src-tauri/crates/gamelib-sideload/src/launch/system_app.rs
  modified:
    - src-tauri/crates/gamelib-proc/src/probe.rs
    - src-tauri/crates/gamelib-launch/src/game/registry.rs
    - src-tauri/crates/gamelib-launch/src/game/record.rs
    - src-tauri/crates/gamelib-launch/src/game/readopt.rs
    - src-tauri/crates/gamelib-launch/src/runner/call_runner.rs
    - src-tauri/crates/gamelib-sideload/src/launch/mod.rs
    - src-tauri/crates/gamelib-sideload/src/launch/steps.rs
    - src-tauri/crates/gamelib-sideload/tests/fixtures/golden/launch/deltas.json
key-decisions:
  - "A native Mac sideload resolving into an .app under /System runs as /usr/bin/open -W -n -a <bundle> --args ...; every other launch is unchanged"
  - "The app is ended by the registry's kill, not the sideload stop, because the quit, the abort id and a stream kill never reach a store"
requirements-completed: [TODO-2026-12-22-sideloaded-apple-system-app-ends-with-sigkill]
duration: 18min
completed: 2026-12-24
actuals:
  tokens: 21982
  tasks: 3
  commits: 3
commits: 3
plan_head_before: 9d814ef288ff0fedce8717777bdf79394d90e94c
plan_head_after: 8a449c4043573a0175886aaee54424026eb6709e
---

# Quick 261224-eqy: Start a sideloaded Apple system app through macOS

**A sideloaded Mac game inside an .app under /System is now opened by macOS instead of being executed, stays tracked until it
closes, and Stop (also after a GameLib restart) ends the app itself. The live check on Chess passed (operator, 2026-12-24).**

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 | 6317d30885 | `pids_running_inside`, `end_opened_app`, `call_runner_opening_app`, the registry kill |
| 2 | 411e611c02 | The system-app rule, the `open` command, the result reading, delta and launch tests |
| 3 | 8a449c4043 | `openedApp` in the launch record and adopted entry; todo moved to `completed/` |

The one deletion in the commits is the todo's `pending/` path (a `git mv`).

## Verify results

| Task | Command | Result |
| ---- | ------- | ------ |
| 1 | `gamelib-proc` tests | 66 (1 ignored) + 6 + 28 + 1 + 17 passed on the first run; one later run failed the flaky test below (16 of 17 in `spec_runner`) |
| 1 | `gamelib-launch` lib, `stub_game`, `golden_runner`, `runner_real` | 317 + 28 + 31 + 13 passed |
| 1 | `opened_app` count in `stub_game` | 4 (expected at least 4) |
| 2 | `gamelib-sideload` tests | 14 + 9 + 28 + 6 + 6 + 5 + 12 passed |
| 2 | `system_app` count in `golden_launch` | 8 (expected at least 7) |
| 2 | delta entry count; only `deltas.json` changed under fixtures | both pass |
| 3 | three crates in full | 809 passed, 0 failed, 1 ignored, 46 test binaries |
| 3 | `opened_app` count in `readopt` | 3 (expected at least 2) |
| 3 | shell `launch_dispatch` | 60 passed |
| 3 | clippy 1.99.1 `-D warnings`, `cargo fmt --check`, `rustfmt --check` | clean |
| 3 | todo moved with one Resolution section; todo gate; `Cargo.lock` unchanged | pass |

Also checked: with the `end_opened_app` call in `GameEntry::kill` disabled, three of the four `stub_game` tests failed (the
fourth is the run without a bundle), and all four passed once it was restored. `cargo check --all-targets` passes for
`gamelib-proc` on linux-gnu, windows-gnu and windows-msvc, and for `gamelib-launch` with `gamelib-sideload` on windows-gnu.

## Deviations from Plan

- **Tests, stronger than asked.** In the tracked-kill and kill-all tests the run's copy of the app ignores SIGTERM (started
  through `/bin/sh` with `trap '' TERM`, which `exec` keeps), so the kill takes the whole grace and "the run does not answer
  before the app is gone" can actually fail.
- **One test added.** `the_record_of_a_run_names_its_opened_app` covers `record_game_spawn` filling the field; without it
  nothing failed if the record stopped naming the app.
- **[Rule 2] Relative path.** The production `real_path` answers `None` for a relative path instead of resolving it against
  GameLib's own folder.
- **`GameLogWriter::warning`** was added for the wrapper line.
- **A third `diag` line** in `end_opened_app`, for a refused (non-`.app` or relative) path. It names no path.
- **Build stubs.** The shell compile also needed `build/icon.png` (copied from `public/`), `build/webviewPreload.js` and
  `build/bin/arm64/darwin`. All stubs were removed afterwards.

Behaviour worth knowing, which follows the plan:

- The "macOS starts it itself" line is the game log's first line, so it takes the log rotation; the run's hand-off then
  carries `rotate: false`.
- The lost-track line is a warning in `gamelib.log` and an error line in the game's log, as the existing "ended badly" lines
  are.

## Issues found, not fixed

- **Flaky test that predates this task:** `gamelib-proc` `spec_runner::on_line_sees_each_stdout_line` sometimes misses the
  last line, the one with no trailing newline (`["a", "b"]` instead of `["a", "b", "c"]`). It failed 1 of 40 runs with this
  change and 3 of 80 runs on an export of the base commit `9d814ef288`; `spec.rs` and the test are unchanged.

## Live check: passed (operator, 2026-12-24)

Run on a dev build from `main` with the fix merged. Steps 5 and 6 were reworded: a normal quit always ends the running game, so
only a crash or a Force Quit leaves one behind.

1. **Passed.** Play the sideloaded Chess. It opens and stays open, and GameLib shows it as playing.
2. **Passed.** Close Chess with Cmd-Q. GameLib shows it as no longer playing, with no error message.
3. **Passed.** Play it again and press Stop in GameLib. Chess closes within about a second.
4. **Passed.** Open Chess from the Finder, then Play it from GameLib and press Stop. Only GameLib's copy closes.
5. **Passed.** Play it, close GameLib and confirm the quit, which says it ends the running game. Chess closes.
6. **Passed.** Play it, Force Quit GameLib (a normal quit always ends the game). Chess stays open. Start GameLib again: Chess shows as playing, and Stop closes it.
7. **Passed.** Play an ordinary sideloaded Mac game (Endless Sky). It starts and stops as before.

Still unverified: clippy and the tests on Linux and Windows (CI), and a type check of `gamelib-launch` and
`gamelib-sideload` for Linux and windows-msvc (the `ring` dependency needs a cross compiler this machine lacks).

## Known Stubs

None.

## Self-Check: PASSED

Checked after writing: the two created source files exist, and `6317d30885`, `411e611c02` and `8a449c4043` are ancestors of
HEAD.
