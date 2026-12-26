---
created: 2026-12-25
title: Three Rust tests fail on a machine whose umask is 002
area: testing
severity: minor
platform: linux
ready: code
files:
  - src-tauri/crates/gamelib-depot/tests/golden.rs
  - src-tauri/crates/gamelib-engine/tests/golden_state.rs
  - src-tauri/crates/gamelib-sideload/tests/golden_launch.rs
---

## Problem

Found by 99-UAT item 88 on Linux, at tag `v0.16.0`. The recorded results hold file modes made under umask 022
(0644, 0755). With umask 002, the default for a user on this Linux machine, new files get 0664 and 0775, and these fail:

- `rust_matches_ts_oracle_on_every_case` (gamelib-depot, `golden`): tree entries differ in `mode`
- `a_corrupt_notices_file_is_kept_on_a_dismissal` (gamelib-engine, `golden_state`): 0664 against 0644
- `every_launch_golden_replays` (gamelib-sideload, `golden_launch`): `native-mac-app--darwin`, 0775 against 0755

Measured: the same three test files pass under `umask 022` and fail under `umask 002`, same build. It is the tests'
assumption; no wrong behaviour of GameLib was seen.

## Solution

Have the tests set the modes of the files they seed, or compare modes after applying the process's umask to the
recorded value. Do not drop the mode comparison. Until then: `(umask 022; cargo test ...)`.

## Resolution (2026-12-27)

Fixed in the tests only; no recorded result was changed.

- `gamelib-engine` and `gamelib-sideload`: the seeded notices file (0644) and `.app` folder (0755) get the recorded mode explicitly.
- `gamelib-depot`: the pipeline creates the files itself, so the test clears the group and other write bits that this machine's umask
  leaves on a new file. Under umask 022, as on CI, that is none, and every mode bit is compared as before.

The three tests pass under umask 002 and 022, and the three whole crates pass under 002. With 0755 changed to 0775 in the depot
recording, that test fails under both, so the comparison still works.
