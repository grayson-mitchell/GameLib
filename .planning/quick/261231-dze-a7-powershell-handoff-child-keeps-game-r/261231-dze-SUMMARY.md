---
quick_id: 261231-dze
status: complete
date: 2026-12-31
commit: 3e1950619a
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/tests/stub_game.rs
---

# Quick 261231-dze: summary

A7 holds on Windows 11 with the real powershell.exe and a stub game: once the first program had exited and only its child
was running, PowerShell was still waiting and the run was still open; the run ended after the child.

- New Windows-only test `the_powershell_form_keeps_the_run_open_until_a_handed_off_child_ends`. The older grandchild test
  passes an empty PATH, so it takes the direct spawn and never showed A7.
- Seen red with `-Wait` removed ("PowerShell stopped waiting while the game's child was running"), then restored.
  The whole file: 20 of 20. The new test alone: 11 of 11. `cargo fmt --check` clean.
- Not shown: a real launcher-style title started from the game page. The operator waived
  that look and closed the todo on the stub test, 2026-12-31.
- Done inline, without the planner and executor agents. `graphify update` was not run.
