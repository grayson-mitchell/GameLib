---
phase: quick-270102-hxn
plan: 01
status: complete
completed: 2027-01-02
requirements: [QUICK-270102-hxn]
---

# An Amazon uninstall is run while the game's page loads: summary

Commit `5e1b36f4e5`. Rust only.

- The details read (`nile install --info`) has the abort id `<app>/install-info`, not the game's own. Install, update, repair,
  import and move claimed the same id, so they are no longer refused either. A real second op still is.
- A read that ends after the game was uninstalled or moved is answered but not cached.
- `run_store` logs "the store uninstall did not run (<fixed word>)", or "gave an unreadable answer". Any text that is not a
  fixed word is logged as "another error".
- New delta `nile-install-info-has-its-own-abort-id`.

## Verified

- With the old id, the new test `an_uninstall_during_the_details_read_is_run` fails with `nile_uninstall:already-running`, on
  a real child process. The cache test fails without its check. All tests of both crates pass on Windows; clippy and the
  format check are clean.

## Not verified

- In the running app: live check I12. The failure of 2027-01-01 left no reason in the log, so that it was this refusal is
  inferred, not seen.

## Found

- GOG has the same fault by the code: todo `2027-01-02-gog-uninstall-is-refused-while-its-page-loads.md`.

## Process

Planned and carried out in the main session, without the planner and executor agents.
