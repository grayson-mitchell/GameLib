---
phase: quick-261223-kus
plan: 01
subsystem: gamelib-launch (install mover, unix `mv -f` fallback)
tags: [move-install, mv-fallback, interrupted-move, copy_into, CR-01, gamelib-safety]
requires:
  - quick-261223-hqo (per-destination move records)
provides:
  - "copy_into: the fallback's in-process copy, which deletes nothing"
  - "MoveSpawner::copy_into seam (default false), LaunchMover and ScriptedMover impls"
  - "a repeat of an interrupted fallback move, and the undo, complete into the folder the move left"
affects:
  - src-tauri/crates/gamelib-launch/src/move_install.rs
  - src-tauri/crates/gamelib-launch/tests/move_install_real.rs
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/move_install.rs
    - src-tauri/crates/gamelib-launch/tests/move_install_real.rs
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json
decisions:
  - "mv -f is only ever run where nothing is at the destination; every existing real folder goes through copy_into"
  - "copy_into never deletes (only its own unfinished temp file); same-named shorter regular files are replaced only inside a folder CR-01 vouches for"
requirements: [todo-2026-12-23-mv-fallback-cannot-take-up-an-interrupted-move]
status: complete
commits: 8
plan_head_before: 85acbba947159bcf87d716f4b24421fad8111294
plan_head_after: 38c80160e55fdec1ec78ec745f145285e37d2aa2
actuals:
  tokens: 9500
  tasks: 3
  commits: 8
---

# Phase quick-261223-kus Plan 01: The mv -f fallback takes up an interrupted move Summary

On a unix move whose rsync probe fails, a repeat of an interrupted move now completes into the folder it left, by an in-process `copy_into` followed by the guarded delete; `mv -f <src> <dst>` is unchanged and runs only where nothing is at the destination.

## Where the fallback is reached

`move_on_unix` handles every non-Windows move. legendary, gog and nile choose `move_on_windows` only for Windows (`gamelib-legendary/src/game/move_install.rs:119`, `gamelib-gog/src/game/move_install.rs:144`, `gamelib-nile/src/game/move_install.rs:142`). `mv -f` runs when the `rsync --version` probe cannot start, times out (5 s) or exits non-zero: Linux with no rsync, macOS only when the probe of `/usr/bin/rsync` fails or times out, never Windows.

## "Records the wrong folder" was already unreachable

At HEAD it was stopped by CR-01's refusal of any existing destination on the fallback (the 98.2 review finding predates CR-01). It stays unreachable: `mv` is never handed an existing path. A real folder goes to `copy_into`, which writes into the destination itself, so the recorded `destination` is where the files are. The real test asserts no `<dst>/Oracle` appears.

## What changed

- `copy_into(source, destination, cap, cancel)` (pub, beside `copy_is_complete`): destination must be a real folder (not a link); walks the source following no link; creates missing folders, copies missing files through a `create_new` `.gamelib-copy-<pid>-<serial>` temp file in 1 MiB chunks (cancel checked per entry and per chunk), sets mode and mtime best effort, `rename`s onto the name; recreates missing links.
- `MoveSpawner::copy_into` (default `false`), `LaunchMover` via `spawn_blocking` + `CancelOnDrop` + `TREE_SIZE_ENTRY_CAP`, `ScriptedMover` answers `!incomplete_copy`. No `MoveCall` variant was added.
- Fallback in `move_on_unix`: nothing at the destination -> the untouched `mv -f` arm; a real folder -> `refuse_occupied` asked again after the probe (CR-01), then `fill_existing_folder` (record, copy, `copy_is_complete`, `remove_old_install`, `record.complete()`); a file or link -> the old `destination-exists` refusal.
- Docs (module header, `source_refusal`, real-test header) and the `move-refuses-an-occupied-destination` delta match the code; the rsync-only skip in `a_recorded_rsync_move_completes_into_what_it_left` is gone.

## Safer-option choices (ambiguities)

- **copy_into never deletes.** It removes only its own unfinished temp file. The old folder goes only through gamelib-safety, after `copy_is_complete`. A stopped copy answers `COPY_INCOMPLETE`, keeps the source, and keeps the record (cleared only if nothing arrived).
- **Same-named files.** A strict never-overwrite cannot finish the resume: the file the interruption cut short has its real name and a short length, so keeping it fails `copy_is_complete` on every repeat. So: a regular file **shorter** than the source is replaced (temp file plus rename, never through a link); the same size is left (arrived); a **longer** file stops the move. This overwrite happens only inside a folder CR-01 lets a mover write into (empty, this game's own recorded folder, or the put-back), asked again right before the copy because the probe can take 5 s. rsync and robocopy already overwrite more than this on resume.
- **Different kinds** (a folder or link where the source has a file, a file or link where it has a folder, a link with another target, fifo/socket/device in the source) stop the move with nothing deleted and nothing written through a link.
- **Not covered (the nesting race):** see below.

## Test counts

| Target | Baseline (HEAD ecb88a1668) | After |
| --- | --- | --- |
| `gamelib-launch --lib -- move_install:: move_record::` | 35 | 38 (one replaced, three guard tests added) |
| `--test move_install_real` | 19 | 20 |
| legendary `golden_move` | 18 | 18 |
| gog `golden_install` | 18 | 18 |
| nile `golden_lifecycle` | 14 | 14 |
| clippy `-p gamelib-launch --all-targets -D warnings` | clean | clean |
| rustfmt (both .rs files) | clean | clean |

All five targets, clippy and rustfmt were run after the last code change (`38c80160e5`). RED was observed for both tests of Task 1 and for case (v) of Task 2, each failing with `DESTINATION_OCCUPIED`.

## Mutation checks (not committed, restored, `git diff` clean afterwards)

1. "link where the source has a file" arm made to fall through to the replace path (`Some((_, length)) =>`): `copy_into_stops_where_a_name_is_something_else_and_writes_through_no_link` FAILED at the link-to-outside-file case. Seen failing, then reverted.
2. "link where the source has a folder" arm made to go into it (`Some((_, _)) =>`): the same test FAILED at the link-to-outside-folder case (the copy answered true instead of false). Seen failing, then reverted.

## Deviations from Plan

**1. [Rule 1 - Test gap] The link-to-file guard did not bite as first written.** With a short source file (`"a longer replacement"`, 20 bytes) a link's own length (the target path text) was longer, so mutation 1 would fall to "not shorter" and still answer false. The source file is now 4096 bytes, so mutation 1 reaches the replace path and the test fails. Commit `b523c8cbf6`.

**2. [Rule 2 - Correctness] Source folder permissions are applied after the walk, not at creation.** The plan said set them on creation. A read-only source folder (for example mode 0o555) would then stop its own files from being copied into the new folder. Folders `copy_into` creates get their permissions at the end, children before parents, best effort. A resume after an interrupted run that created a folder but never reached the end leaves that folder with default permissions (a cut-off `mv` has the same property).

**3. [Rule 1 - Lint] Clippy flagged an unused `before` in the cap test** (my cleanup missed it). The test now asserts the source is untouched after the capped call. Commit `38c80160e5`. Gates were re-run after it.

**4. Case (vii) added inside the existing fallback test, not a new test**, to pin "an unrecorded folder that fills during the rsync probe is still refused", so the lib count stays at the plan's 38.

## Not covered (for the orchestrator to route)

- **The nesting race** between the check and `mv`'s own stat: something creating a folder at the destination in that instant would still nest the install under `mv -f`. Closing it needs an in-process rename (BSD/macOS `mv` has no `-T`), which changes the argv the legendary, gog and nile goldens pin. Out of scope; T-kus-06 accepted.
- **`.gamelib-copy-*` temp files** left in the game folder by a hard kill mid-file are not swept: sweeping is a delete. A later successful copy leaves them there (the old folder's delete does not reach them, they sit in the destination).
- **No live run** of a real cross-filesystem `mv` interrupted on a Linux machine without rsync. The real-filesystem test builds the leftover by hand, with a rsync-less mover over real files.
- On this macOS host the un-skipped `a_recorded_rsync_move_completes_into_what_it_left` runs over the real rsync; its fallback twin is `an_interrupted_fallback_move_is_taken_up_again_into_the_folder_it_left`.

## Known Stubs

None.

## Threat Flags

None beyond the plan's register (T-kus-01 to T-kus-06): no new network, auth or schema surface.

## Self-Check: PASSED

- Files exist: `move_install.rs`, `move_install_real.rs`, `deltas.json` (all modified, committed; working tree clean).
- Commits exist: `e614a9b26a`, `266ccdc5aa`, `4c38d93b79`, `7032ee0e97`, `6d3aaf673e`, `b523c8cbf6`, `be5f4ddf70`, `38c80160e5` (8, measured from the ledger base `85acbba947`).
