---
phase: quick-261229-vhm
plan: 01
subsystem: shortcuts
status: complete
completed: 2026-12-29
commits: [fd7c3394d3]
---

# Shortcut and Steam bridge deletes: summary

## Audit

| Delete | Can take a user folder | Outcome |
| --- | --- | --- |
| `shortcuts/remove.rs`, shortcut and legacy stem-less files | Yes: a bundle in `~/Applications` or on the Desktop goes whole, with anything put in it | Asks the list |
| `shortcuts/mac.rs` `clear_proven`, before a rewrite or a Desktop link | Yes, same bundles | Asks the list. Not in the todo: it was a raw `remove_dir_all` with no guard at all |
| `shortcuts/steam/art.rs`, grid art | Only a folder standing at a grid file's name, under the Steam folder | Asks the list |
| `steambridge/clone/fs.rs` `guarded_remove`, all callers | No: GameLib's own names under `<app>/steam-bridge` or `<bottle>/.gamelib-restore` | Comment, no change |
| Single-file `remove_file` calls in both crates (temp files, half-written files, config and forwarder DLLs) | No: they cannot remove a folder | No change |

`shortcuts/guarded.rs` is now the crate's one delete that can take a folder. `gamelib-shortcuts` gained a dependency on
`gamelib-engine` for the list; no new package.

## What behaves differently

- A GameLib shortcut that is, or holds, a protected root (home, app folder, `defaultInstallPath`, `sharedWinePrefix` and
  the rest) is kept and reported in `refused`; an add over it fails with "the shortcut already there could not be removed".

## Deviations

- Planned and executed inline, without the planner and executor agents.

## Verified

All `gamelib-shortcuts` tests, 46 `gamelib-steambridge` clone tests, 41 shell shortcut tests, clippy with `-D warnings` on
the three crates, `cargo fmt --check`. The five new tests failed with the guard off. macOS only; not run live.
