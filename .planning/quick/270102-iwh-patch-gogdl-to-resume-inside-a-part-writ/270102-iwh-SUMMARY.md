---
phase: quick-270102-iwh
plan: 01
status: complete
---

# Patch gogdl to resume inside a part-written file: summary

GameLib has a patch for gogdl 1.4.1 in `meta/gogdl/` (what it does: its README), commit `4f932ac278`. It is not published or pinned, so GameLib still
ships upstream's gogdl: todo `2027-01-02-publish-and-pin-the-patched-gogdl.md`.

## Verified (Windows)

- `test_resume.py`, with the real processes, killed the way a Pause kills them: 20 of 20, for generation 1 and 2, a Linux game, an update and a
  patch. On upstream's source the 13 resume tests fail and the 7 controls pass.
- `build.py build` makes a `gogdl.exe` that reports `1.4.1-gamelib.1`.
- cargo test of gamelib-gog and gamelib-core; codecheck, lint, find-deadcode. jest (Meta): the new and changed suites pass. 4 tests in 3 other
  suites fail, on files this task did not touch: `mainWindowLookup` (2), `rustSourceRules` (`auto_cloud/sync.rs`) and `shellLogCategoryOnly`
  (`dev_drive.rs`).

## Not verified

- A real GOG download with the patched build: live check C11.
- Linux, Windows arm64 and macOS. The workflow runs the tests and builds there, and has not run yet.

## Found on the way

- Upstream's gogdl trusts what it finds in its cache after a kill, also half a chunk. In the patch a chunk gets its name once it is whole.
- Upstream waits forever when a file it reads from is too short. The patch makes that an error.
- The patch does not save what was downloaded and not yet written (up to 1 GiB).
