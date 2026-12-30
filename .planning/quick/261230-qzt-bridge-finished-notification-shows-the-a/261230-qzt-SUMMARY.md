---
phase: quick-261230-qzt
plan: 01
status: complete
live_gate: owed
---

# Summary: a finished bridge game's notification shows its name

Code commit: `3560a330e0`. Planned and executed inline, without planner or executor agents.

- `known_title` in `gamelib-steambridge/src/prod.rs` reads the library record, then the metadata record. The install port,
  the session port, the helper's waiting notice and the launch head's notices all use it.
- `Notifier::notify` takes an optional title; the shell shows `gamelib:notify.unknownGame` ("A game") for none.

Tests: gamelib-steambridge 1336 unit and 552 integration passed; the shell's 649 `dispatch` tests passed (not its whole
suite). Clippy, `cargo fmt --check` and the planning gates are clean. The planning files are prettier-ignored.

Not changed: with no title in either record, texts other than this notification (the update and verify refusals, the
launch head's and the session's dialogs) still fall back to the app id.
