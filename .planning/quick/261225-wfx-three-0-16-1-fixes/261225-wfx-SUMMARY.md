---
phase: quick-261225-wfx
plan: 01
subsystem: shell
tags: [macos, windows, login, steam, 0.16.1]
status: complete
commits: 3
---

# Quick 261225-wfx: three fixes for 0.16.1

Three faults from the 99-20 sittings are fixed in code. The macOS one passed live for GOG; the two Windows ones are not checked live yet.

- `b6c44f806d` macOS, no folder window after a sign-in: every successful sign-in closed the login window without `endSheet:`. The sheet now ends first.
- `4b7ab7cb39` Windows, a Steam game stays on Playing: Windows keeps an exited process readable while any program holds a handle to it, so its
  start stamp never went away. `ProcStampedKill::stamp_of` now asks `is_alive` first. That Steam holds the handle is inferred from the log (no
  line after `running:`) and the code, not measured. `probe::start_time` itself is unchanged: the job and adopt code read it for ended leaders.
- `6192a4da2e` Windows, console windows: every helper run through `call_runner` and every `ProcRunner` child now starts without one. A game launch
  through legendary, gogdl or nile keeps its console, because a console game needs it.

## Checks

- `cargo test` for gamelib-proc, -launch, -steamlaunch, -gog, -nile, -legendary: all pass. Shell: 2175 pass. tauriShellSource: 310 pass.
- clippy with `-D warnings` and fmt clean on macOS; gamelib-proc also for the Windows target.
- The new test `an_exited_process_that_is_still_held_has_no_stamp` also passes on macOS without the fix, because macOS does not keep the
  stamp. Only Windows (and Linux) can show it red, and that was not done. gamelib-steamlaunch was not compiled for Windows here; CI does both.

## Live checks owed

- macOS: passed for GOG on a development build (2026-12-25). Left: Amazon and Humble (the other kind of window), and a cancelled sign-in.
- Windows: play a Steam game and quit it from inside: the button goes back to Play and play time is recorded. Refresh opens no console window.
