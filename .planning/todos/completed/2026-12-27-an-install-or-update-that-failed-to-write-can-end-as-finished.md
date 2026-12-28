---
created: 2026-12-27
title: "An Epic, GOG or Amazon install or update that failed (for example on a full disk) can be recorded as finished"
area: downloads
severity: major
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-legendary/src/game/install.rs
  - src-tauri/crates/gamelib-legendary/src/game/update.rs
  - src-tauri/crates/gamelib-nile/src/game/install.rs
  - src-tauri/crates/gamelib-gog/src/game/install.rs
resolved: 2026-12-28
resolution: "Quick 261228-8i2. Live checks: 2026-12-28-live-checks-of-failed-installs-and-updates.md"
---

## Problem

The store helpers can exit 0 after a run that failed, and GameLib takes exit 0 for success. Read by the planner of quick 261227-hqh in the
source of the pinned versions; not reproduced live:

- legendary 0.21.0: a downloader error, a failed file write, a missing manifest, "Failed to acquire installed data lock".
- gogdl 1.3.0: "Task writer failed". On Linux it can also go on after it failed to fetch the game data.
- nile 1.2.0: no disk space, a checksum error, no manifest. It prints "Download complete" even after refusing. It does not report a file
  it could not download.

A likely case was seen on 2026-12-25 (99-20 Sitting W, item 46): Trash Goblin (Epic) ended "Finished installing" with no error while C:
was full for a few minutes, and Verify later found a damaged file.

## What is already planned

- 261227-hqe makes gogdl's "Task writer failed" a failure for install, update, redistributables and repair.
- 261227-hqh gives Verify a table of the lines each helper prints, for success and for failure. It covers Verify only.

## Solution

After both have landed: use that table for installs and updates too, for legendary and nile first and then what is left for gogdl. A run
that exits 0 with a known failure line is a failure, and the message names a full disk when that is the cause. Decide what an exit 0 with
no known line means for an install: calling every such run failed would be worse than today if a helper changes its wording.

Live check: install a game from each store to a small volume that fills up during the download.

## Also from the 261227-hqh verification (2026-12-27)

- Amazon Verify can still say "Finished Repairing" after a failed repair. nile 1.2.0 runs each file in a thread pool and never looks at
  an exception a worker raised, so a lost connection, a write error or an unreadable file prints nothing, and "Download complete" still
  follows. Reading its output is not enough for Amazon: compare the files with the manifest after the run, for Verify and for installs.
- A Steam bridge Verify that skipped a depot and repaired nothing ends as "Finished Repairing" with the success colour
  (`src-tauri/crates/gamelib-steambridge/src/maintenance/verify.rs`, `src-tauri/crates/gamelib-app/src/repair.rs`). Say that it was
  only partly checked.
