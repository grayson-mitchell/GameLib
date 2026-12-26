---
phase: quick-261227-en4
plan: 01
subsystem: packaging
tags: [linux, appimage, updater, environment]
status: complete
commits: 1
---

# Quick 261227-en4: stale AppImage paths after a self-update on Linux

`5a4d775f21`. Todo `2026-12-27-relaunch-after-linux-self-update-keeps-the-old-appimage-environment.md` (99-UAT item 93), fixed in code; it stays pending for the live check.

- After a self-update or a restart from the app, programs GameLib starts no longer get the old AppImage mount's entries in `PATH`,
  `LD_LIBRARY_PATH`, `XDG_DATA_DIRS` and the other list variables.
- The fix is in the version that is started, so it also covers updates from 0.16.0 and 0.16.1.
- Entries of other programs' AppImages, and the user's own, are kept.

## Checks (Linux)

- The new test, built from the shape measured live, failed before the change and passes after it. `gamelib-core` 50 passed,
  `gamelib-proc` all passed (1 ignored), clippy and rustfmt clean, `rustSourceRules` and `tauriShellSource` 412 passed.
- Not run: the shell crate, macOS and Windows (CI). The module does nothing outside Linux.

## Not changed

- GameLib's own process still has the old entries behind the new ones, so its own libraries come first.
- The old AppImage's process and mount stay until the updated GameLib is closed (about 133 MB in `/tmp`), as measured in item 93.

## Live check owed

At the next real update to a version with this fix: right after the relaunch, `/proc/<pid>/environ` of a helper holds no `.mount_GameLi`.

## Process

Done inline, without a planner or executor agent: one file.
