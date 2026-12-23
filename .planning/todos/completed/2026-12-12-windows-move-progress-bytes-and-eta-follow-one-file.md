---
created: 2026-12-12T00:00:00.000Z
title: "The Windows move's derived bytes and ETA follow robocopy's per-file percent, not the tree (91 review WR-02)"
area: launch
files:
  - src-tauri/crates/gamelib-launch/src/move_install.rs (robocopy_bytes_and_eta :315-340, used at :631)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/deltas.json (move-windows-robocopy-progress-has-bytes-and-eta)
  - .planning/phases/91-epic-legendary-runner/91-REVIEW.md (WR-02)
severity: medium
platform: any
ready: code
---

## Problem

Found by the Phase 91 round-3 code review (2026-12-12, WR-02). Plan 91.2-20 made the Windows move send
`bytes = tree_total * percent / 100` and an ETA derived from it. Robocopy's percent runs from 0 to 100 for each file, not for
the tree (the delta `move-windows-robocopy-progress-has-bytes-and-eta` says so), and with `/NDL /NJS` every file prints its
own percent. For a game folder of thousands of files most progress chunks read 100%, so the renderer is told the whole tree
is moved with an ETA of 0:00:00 for most of the move, and the ETA restarts on each large file. The earlier blank figure was
honest; this one is a wrong number shown to the user. The delta acknowledges it and defers the check to Phase 99's live
Windows run.

## Fix

Either leave `bytes` and `eta` blank until the figure can be cumulative, or make it cumulative: have the size walk
(`walk_size` already visits each file) return a name-to-size map, keep a running `completed` total in the observer, add the
finished file's size each time `current_file` changes, and send `bytes = completed + size(current) * percent / 100`. Keep the
blank fallback when the map has no entry for a file name. Update the delta text and the robocopy progress unit tests with a
multi-file fixture (several files each reaching 100%) that asserts the figure rises across files.

The parse and arithmetic are testable on any OS from recorded robocopy output; the live look at the bar belongs to Phase 99's
Windows check.

## Resolution (2026-12-23, quick 261223-mnh)

The user chose blank bytes and ETA, reversing D-48 D. `robocopy_bytes_and_eta`, the `tree_size` seam and the golden delta are deleted. The percent is still robocopy's own, per file.
