---
phase: quick-261229-d6g
plan: 01
subsystem: gog-downloads
status: complete
tags: [gog, gogdl, downloads, windows]
---

# A gogdl run that printed nothing is a failed download

Commit `29c15c29ba`.

- The log of the failed resume (Empire Earth, 2026-12-25 11:35:53) shows that gogdl ended without printing a word.
- An install or update whose gogdl printed nothing and wrote no manifest now answers an error; nothing is recorded, and the saved size
  stays for the retry. It was recorded as installed before, marked "not confirmed".
- On Windows the exit code of a store helper is always read as 0, because it runs under `Start-Process -Wait`. Filed as
  `2026-12-29-windows-helper-exit-codes-are-lost-behind-start-process.md`, not fixed here.

**Not known:** why gogdl ended silently. **Not tried in the live app.**

All gamelib-gog tests, the gamelib-launch lib tests, the helper_output tests, clippy and rustfmt pass on Windows. Planned and written
inline, without the planner and executor agents.
