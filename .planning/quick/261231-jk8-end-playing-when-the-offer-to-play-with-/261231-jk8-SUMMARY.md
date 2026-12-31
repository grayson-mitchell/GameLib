---
phase: quick-261231-jk8
plan: 01
subsystem: steamlaunch
status: complete
tags: [rust, steam, launch-without-steam]
metrics:
  tasks: 1
  completed: 2026-12-31
---

# Quick 261231-jk8: Playing ends with the offer to play with Steam

- Commit: `36f3963372`. Planned and built inline, without subagents.
- `done` goes out right after the offer. The follow still looks until its window ends: a game that comes up then is Playing
  again, and a Play that joins it shows Launching.
- Two new tests; five existing ones now expect the extra `done` and `playing`. The tests were run only after the change.
- 21 suites, 481 passed; clippy, fmt, the shell's `cargo check` and `rustSourceRules.test.ts` pass.
- The after script still runs when the follow's window ends, as before.

## Live check (passed 2026-12-31 on macOS)

Avadon 2 with "Launch without Steam" on: answer No to the message. The page shows Play.
