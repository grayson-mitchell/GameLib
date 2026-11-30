---
created: 2026-11-25T14:00:00.000Z
title: "The GOG GalaxyCommunication dummy step copies to an empty path when winepath answers nothing"
area: launch
files:
  - src/backend/launcher.ts:1105-1135 (getWinePath, then existsSync/mkdirSync(dirname)/copyFile on its answer)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/prepare_wine/expected/named-gog-dummy-winepath-empty/begin.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.1-03 prepare_wine golden (`named-gog-dummy-winepath-empty`, D-20: kept as recorded, not fixed
there). When `winepath -u` answers an empty string (the prefix could not be read), `getWinePath` logs "Couldn't get
wine path" and returns `''`. The step does not stop on it: `existsSync('')` is false, `mkdirSync(dirname(''))`
creates `.` (the sidecar's working directory, already there) and `copyFile(dummy, '')` throws, which the catch logs
as "Failed to install GalaxyCommunication dummy into the prefix". The launch goes on, so nothing is broken, but two
error lines and a filesystem call on `''` stand where an early skip would do.

## Solution

Not part of the port. Skip the step when the translated path is empty (one warning), in the Rust op and the golden
together, as one deliberate change recorded in `deltas.json`.

## Resolution (quick 261128-a20, 2026-11-28)

**Cause.** Since 88.1-13 the Rust op made no filesystem call on an empty winepath answer (T-88.1-33), but it still
wrote two error lines for it: `get_wine_path`'s `Couldn't get wine path`, then the caller's `Failed to install
GalaxyCommunication dummy into the prefix`.

**Change.** `wine_path_answer` is the unlogged winepath core. `install_galaxy_dummy` calls it and, on an empty answer,
skips the step with the one fixed warning `Skipped the GalaxyCommunication dummy: winepath gave no path for it in the
prefix`, makes no folder, copy or `sc create`, and answers `Ok(())`. `get_wine_path` keeps its error line for 88.2's
runner `getWinePath`. A non-empty answer and a real copy or folder failure behave as before.

**Golden.** `golden/prepare_wine/deltas.json` records `galaxy-dummy-skips-empty-winepath`. The 23 recorded cases that
hold the pair stay byte-identical, and the replay compares the warning in place of their two error lines.
`winepath-error-line-fixed-text` and `dummy-failure-line-fixed-text` are retired from the replay's in-code deltas
(11 to 10), since only those cases used them.

**TS side.** The `files:` path `src/backend/launcher.ts` no longer exists. It was deleted in 88.3-17 (`6a42fbb6e`), and
the prepare_wine oracle in 88.1-15 (`5b80dd483`), so nothing on the TS side changes.

**Verified.** On the Windows host (commit `10cba6fe5`): lib `prepare::` 31 passed, `golden_launch` 4 passed,
`golden_wine_path` 3 passed, clippy `-D warnings` and `cargo fmt --check` clean. The cfg(unix) `prepare_wine` replay
was not run locally; it is owed to CI's `ubuntu-latest` and `macos-latest` legs of `rust-test.yml`.
