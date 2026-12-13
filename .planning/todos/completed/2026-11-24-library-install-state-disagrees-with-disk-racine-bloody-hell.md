---
created: 2026-11-24T10:00:00.000Z
title: "Library install state disagrees with disk: Racine shows not installed, Bloody Hell's path is broken"
area: library
status: CLOSED
closed: 2026-12-14
closed_by: '92-18 (the Rust library reconciles and marks the missing folder) and 92.1-10 a53ae37a86 (library.gog is the router, so the Rust library serves the app); the live proof is the 92.2 gate item 3, whose Required-literals row for `gog library: install folder missing for <appName>` 92.1-15 pins'
files:
  - src/backend/storeManagers/gog (gog_library.json and gog_store/installed.json, the two stores that disagree)
severity: medium
platform: macos
ready: live-gate
---

## Problem

In the 87-59 live gate (2026-11-24), two GOG titles showed install state that disagrees with the disk:

- Racine (GOG 1192621307) is installed on disk and listed installed in `gog_store/installed.json`, but `gog_library.json` says
  `is_installed: False`, so the library hides it as not installed.
- Bloody Hell's stored install path points at a folder that does not exist (`Bloody Hell x`, next to the real one under
  `~/Games/GameLib`).

The gate bottles for both existed, so item 3 could not use them. It is not known which build or action produced the
disagreement; the profile predates the Phase 87 run.

## Not fixed in Phase 87

Recorded from the 87-59 run's non-gate observations. The user decided on 2026-11-24 to fix the five gate findings (F1 to F5)
and the engine log in Phase 87 and to track the rest as todos, so this is deliberately not planned there.

## To do

Find which writer updates `gog_library.json` after an install and why it left Racine as not installed, and decide whether the
library should reconcile against `installed.json` and the disk on load. Check the Bloody Hell path against the folder name
(a trailing character) before assuming a code defect.

## Debug 2026-12-12 (`.planning/debug/resolved/gog-install-state-vs-disk.md`)

No code defect. `gog_library.json` never stores install state (every installed GOG title reads `is_installed: False`); installed
state is overlaid from `installed.json` at read time. Racine was missing from the library because it was on the hidden-games list
(the user hid it during testing). Bloody Hell's folder was renamed by hand to `Bloody Hell x`, the reverse of what is written
above. The remaining gap (no load-time mark for a missing install folder) is Phase 92 plan 92-18 Task 3, which closes this todo.

## 92-18 (2026-12-12)

The Rust GOG library (`gamelib-gog`, `library/overlay.rs`) reconciles install state with `installed.json` and the disk, as the
deltas.json key `gog-library-reconciles-install-state-and-marks-missing-folder` in `golden/library`, in the commit
`fix(92-18): GOG library reconciles install state with installed.json and marks a missing folder (D-09, delta)`:

- the installed overlay is computed at every read, mirror frame and push, never stored, so a read is never older than the
  installed map (the Racine live observation was an overlay/push timing problem, not persisted data);
- an entry that still says `is_installed: true` with no `installed.json` record reads not installed;
- an installed record whose `install_path` is not on disk is marked missing: `LibraryInner.missing`, the mirror frame key
  `missingInstallFolders` (always on a full frame and the snapshot; on an incremental frame when the set moved), and one Warning
  `gog library: install folder missing for <appName>` when it becomes missing. The path is never rewritten and the record is
  kept (Bloody Hell's folder was renamed by hand, so the record is right and the mark is what the renderer shows, D-14).

Closed by 92.1 once the Rust library serves the app: the TS `GogLibraryMirror` reads `missingInstallFolders`, and the live proof
is gate item 3 of 92.2.

## Closed 2026-12-14 (92.1-15)

The Rust library serves the app since 92.1-10 (`a53ae37a86`: `library.gog` is the router, the GOG online legs run once, in Rust).
The D-09 line is pinned two ways: `a_missing_install_folder_rides_a_full_frame_and_any_frame_where_it_moved` in
`src-tauri/crates/gamelib-gog/tests/mirror.rs` (one Warning when the folder becomes missing, none while it stays so, a second when
it goes again) and `gogGateLiterals.test.ts` (the text is in the production code of `library/overlay.rs`). The live proof is item 3
of the 92.2 gate (`92.2-HUMAN-UAT.md`), the first owed line of 92-18 in `92-HANDOFF.md` `## 92.1`.
