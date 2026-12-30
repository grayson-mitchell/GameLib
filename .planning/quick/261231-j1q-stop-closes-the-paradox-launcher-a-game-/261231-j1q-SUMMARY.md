---
phase: quick-261231-j1q
plan: 01
subsystem: steamlaunch
status: complete
tags: [rust, steam, stop, launcher]
metrics:
  tasks: 1
  completed: 2026-12-31
---

# Quick 261231-j1q: Stop closes the Paradox Launcher

Stop on a game whose own files declare the Paradox Launcher now ends that launcher too, but only processes that started at
or after the launch (user decision, 2026-12-31; it replaces T-shw-02 of 261206-shw). The same for a launch through Steam, a
game followed again after a restart, and a quit that stops the game. The after script waits for the launcher as well.

- Commit: `021b1a3816`. Planned and built inline, without subagents.
- Five changed or new tests failed before the fix. After it: 21 suites, 479 passed; clippy, fmt, the shell's
  `cargo check` and `rustSourceRules.test.ts` pass. The golden stop cases are unchanged.

## Known limits

- A launcher the game does not declare in a way GameLib knows (only Paradox on macOS) is still not closed.
- One Paradox Launcher is shared by all Paradox games: Stop on the game that opened it closes it for the others.
- When GameLib's own first process still runs, Stop ends that process's tree and does not look for the launcher.

## Live check (passed 2026-12-31 on macOS)

Steps 2 to 6 of the todo `2026-12-30-restart-forgets-a-game-that-was-handed-over`, which include Stop on the launcher.
