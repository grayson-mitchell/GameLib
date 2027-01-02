---
phase: quick-270102-sl3
plan: 01
status: complete
completed: 2027-01-02
requirements: [QUICK-270102-sl3]
---

# A GOG uninstall is run while the game's page loads: summary

Commit `47b6600306`. Rust only.

- The game page's read (`gogdl info`) has the abort id `<app>/install-info`, not the game's own. Install, update, repair,
  import and move claimed the same id, so they are no longer refused either. A real second op still is.
- The info an install, update or import reads for itself keeps the app name, so a cancel of the op still ends it.
- No cache check was needed, unlike Amazon: the cached GOG info holds only what `gogdl info` said, nothing of the installed
  record. The test pins that.
- New delta `gog-install-info-has-its-own-abort-id`.

## Verified

- With the old id, the new test `an_uninstall_during_the_details_read_is_run` fails with `gog_uninstall:already-running`, on
  a real child process. All tests of the crate pass on Windows; clippy and the format check are clean.

## Not verified

- In the running app: live check I13.

## Process

Planned and carried out in the main session, without the planner and executor agents.
