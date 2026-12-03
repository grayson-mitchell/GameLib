---
created: 2026-11-29T18:00:00.000Z
title: "A confirmed-absent uninstall for an app with no library entry shows a Game Uninstalled notification with an empty title"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src/backend/storeManagers/steam/library/uninstallPolling.ts
found_by: '89-04 recorded it (`write_sites--poll-uninstall-native-no-entry`); 89-21 filed it.'
---

## Problem

With every root confirmed absent and no library entry, the tick still sends `gameStatusUpdate` `done` and the uninstalled toast, with an empty title. (The surviving-copy variant is `2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md`.)

## Copied, not fixed (D-20)

`Owner::uninstall_observe` takes the full-uninstall effects for an absent entry, as the golden records.

## Fix

Send no toast when the owner holds no entry (the status can still go out). Record a golden case first.

## Resolution (2026-12-03)

Fixed in quick 261203-qap (fix commit `3cc01109a`, on RED commit `ec85bbf4d`). `uninstall_absent` in
`src-tauri/crates/gamelib-steamlib/src/reconcile.rs` now has a `(None, None)` arm: every root confirmed absent and no entry
sends `gameStatusUpdate` `done` alone, with no toast, and writes and fabricates nothing.

Where this todo was not exact: the golden case it asks to be recorded first already existed
(`write_sites--poll-uninstall-native-no-entry`, recorded in 89-04). It stays as recorded and replays as a named delta in
`tests/fixtures/golden/write_sites/deltas.json`: the recorded events minus their one `notification:show`, after asserting
the recording held exactly that one untitled `notify.uninstalled`. A guard test ties `deltas.json` to the replay's own
delta list.

RED, before the fix: the guard test failed with `left: {}` against `right: {"write_sites--poll-uninstall-native-no-entry"}`
(no `deltas.json` yet), and the replay failed at "write_sites--poll-uninstall-native-no-entry: pushes, status and
notification in order", the owner still sending the untitled `notify.uninstalled`.

The TS file this todo names, `src/backend/storeManagers/steam/library/uninstallPolling.ts`, holds no branch any more: since Phase 89 `pollUninstallOnce` only awaits `steamlibUninstallObserve`, so its change is its doc comment (docs commit `d662aff28`). `gamelib-steampoll`'s uninstall loop was left as it is: its notice title comes from the poll's cached title, set from the entry when the uninstall started.

Evidence (run on Windows, `-j 2`). Before this task the whole `gamelib-steamlib` crate was 156 passed, 0 failed, with `golden_write_sites` 3 passed; after it, 158 passed, 0 failed, with `golden_write_sites` 5 passed and `golden write_sites(uninstall): compared 11`. Pinned clippy (1.99.1) shows 0 warnings in `gamelib-steamlib` before and after, and `cargo fmt --check` is clean. The 24 recordings and `MANIFEST.json` are unchanged: `write_sites/deltas.json` is the only golden path in the task's commits. The two source-gate jest suites (`steamLibPortComplete`, `steamLibShimSchedule`) are 104 passed before and after the doc-comment change.
