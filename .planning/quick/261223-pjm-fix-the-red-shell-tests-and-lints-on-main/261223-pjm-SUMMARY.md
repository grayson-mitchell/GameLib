---
phase: quick-261223-pjm
plan: 01
status: complete
completed: 2026-12-23
commits: [25f3f946aa]
---

# Quick 261223-pjm: the shell tests and lints that were red on main

- A game stop that fails during a quit logged the raw error text, which can hold a path. It now logs the store's fixed name.
- The Steam cancel-delete test expected `Refused` for "install restarted"; cbe2d9d43d made that `NothingToDelete` on purpose. Another
  session fixed the same test first (6dfdf1fb1b); its version is the one kept.
- The launch funnel test names `wake_lock_start_shared`; the unused `wake_lock_start` is deleted.
- `deep_link_diag`, `deep_link_intake` and `game_in_flight` are in the shell source list, so the source checks cover them.
- `0 * MS` is `Duration::ZERO`.

## Verified
- `cargo test -p gamelib-shell`: 2146 passed, 0 failed. Clippy ratchet: PASS (darwin). fmt ok. `shellLogCategoryOnly` passes.
- Backend and Meta jest: only the C++ compile tests failed in the fresh worktree, where the zig download never arrived; the same three files
  pass in the main checkout.

## Not verified
- Linux and Windows.
