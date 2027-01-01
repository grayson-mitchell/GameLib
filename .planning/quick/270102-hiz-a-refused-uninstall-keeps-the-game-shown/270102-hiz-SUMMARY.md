---
phase: quick-270102-hiz
plan: 01
status: complete
---

# A refused uninstall keeps the game shown as playing: summary

Commit `b3cd04b007`. Rust only.

Sending `playing` again after the `done` was not done: the `done` also counted as the end of the game for its play time, and a game that ended
in between would have stayed Playing for good.

It covers every uninstall of a Steam game that did not happen, not only the "is running" refusal, and bridge games too.

## Verified

- All tests of `gamelib-steaminstall`, `gamelib-app` and `gamelib-steamlaunch`; the shell's 54 uninstall tests. No new clippy warning.
- Not seen in the app. Live check E16 on macOS (`node uninstall.mjs refuse`) is owed.

## Left as it is

- On macOS with "Delete Steam games directly in GameLib" off, a running game is handed to Steam without a check. When the user cancels there,
  the uninstall poll sends a `done`, which should end the Playing status the same way. Read in the code, not tried.
- Other stores make no running check, so they are not covered.
