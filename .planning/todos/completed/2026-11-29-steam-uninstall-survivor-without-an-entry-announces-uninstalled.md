---
created: 2026-11-29T12:00:00.000Z
title: "An uninstall with a surviving copy and no library entry announces \"Game Uninstalled\""
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/library/uninstallPolling.ts
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
---

## Problem

`pollUninstallOnce` takes its copy-survives branch only when the library holds an entry (`survivorSource && survivor.installPath
&& existing`). With a surviving copy and no entry it falls through to the full-uninstall branch, which sends `gameStatusUpdate`
`done` and the `notify.uninstalled` toast with an empty title, although another copy is still installed.

No recorded golden has this shape (`write_sites--poll-uninstall-native-no-entry` has no survivor).

## Copied, not fixed (D-20)

`Owner::uninstall_observe` takes the same branches: an absent entry goes to the full-uninstall effects whatever the probe
found. The owner never fabricates an entry, so the entry-less case can only arise from a race with a Refresh.

## Fix

Send the copy-survives notice (with the survivor's label) whether or not the entry exists, and no uninstall toast. A golden
case for it must be recorded first, because none exists.

## Resolution (2026-12-03)

Fixed in quick 261203-qap (fix commit `86a123c3c`, on RED commit `a47b4f4be`). The survivor arm of `uninstall_absent` in
`src-tauri/crates/gamelib-steamlib/src/reconcile.rs` now matches with or without an entry: a surviving copy sends
`gameStatusUpdate` `done` and the `gamelib:steam.uninstall.copySurvives` notice, never `notify.uninstalled`. With no entry
nothing is written and no entry is fabricated.

Where this todo was not exact:

- No case could be recorded first: the `write_sites` oracle (`steamLibWriteSites.oracle.test.ts`) and the TS branches it
  recorded were deleted in 89-19. The replay instead derives one case from each of the three recorded survivor cases
  (`write_sites--poll-uninstall-native-survivor`, `-bottle-survivor`, `-bridge-survivor`) with the library emptied, in
  `a_surviving_copy_without_an_entry_sends_the_copy_survives_notice_and_writes_nothing`, and `write_sites/deltas.json`
  names the rule `uninstall-survivor-without-an-entry`.
- The notice's title is empty, since there is no entry to name. Its body carries the removed and survivor labels, the same
  as with an entry: the test asserts the whole body (key, default and both labels) equals the one the same case sends with
  its recorded entry.

RED, before the fix: the derived test failed at "write_sites--poll-uninstall-bottle-survivor: status, then the
copy-survives notice", the owner sending `notify.uninstalled` with an empty title.

The TS file this todo names, `src/backend/storeManagers/steam/library/uninstallPolling.ts`, holds no branch any more: since Phase 89 `pollUninstallOnce` only awaits `steamlibUninstallObserve`, so its change is its doc comment (docs commit `d662aff28`). `gamelib-steampoll`'s uninstall loop was left as it is: its notice title comes from the poll's cached title, set from the entry when the uninstall started.

Evidence (run on Windows, `-j 2`). Before this task the whole `gamelib-steamlib` crate was 156 passed, 0 failed, with `golden_write_sites` 3 passed; after it, 158 passed, 0 failed, with `golden_write_sites` 5 passed and `golden write_sites(uninstall): compared 11`. Pinned clippy (1.99.1) shows 0 warnings in `gamelib-steamlib` before and after, and `cargo fmt --check` is clean. The 24 recordings and `MANIFEST.json` are unchanged: `write_sites/deltas.json` is the only golden path in the task's commits. The two source-gate jest suites (`steamLibPortComplete`, `steamLibShimSchedule`) are 104 passed before and after the doc-comment change.
