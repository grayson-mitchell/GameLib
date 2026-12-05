---
created: 2026-11-29T12:00:00.000Z
title: "An uninstall whose surviving copy has a non-numeric SizeOnDisk changes nothing and says nothing"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/library/uninstallPolling.ts
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
---

## Problem

`pollUninstallOnce` formats a surviving copy's size with `getFileSize(Number(survivor.sizeOnDisk ?? '0'))`, which throws on
a value that is not a number. The throw leaves the poll before the library is updated, before `gameStatusUpdate` `done`, and
before the notification, so the removed copy's badge stays on its stale path and the user gets no feedback. The poll tries
again on its next tick and throws again until its cap.

Found by golden `write_sites--poll-uninstall-size-not-numeric` (89-04): no emits, the entry unchanged, the reply
`threw: TypeError: Invalid number`. The state-event handler path coerces the same value to 0 bytes.

## Copied, not fixed (D-20)

`Owner::uninstall_observe` returns the same no-change result and logs one line (appId only). The replay matches the golden
(`golden write_sites(uninstall)`).

## Fix

Coerce as `sizeOnDiskBytes` does, so the entry re-points at the surviving copy with `install_size: "0 B"`. That changes the
effects of the case (a push, `done` and a toast appear), so it is a golden update with a `deltas.json` entry in
`golden/write_sites`.

## Resolution (2026-12-03)

Fixed in quick 261203-qap (fix commit `86a123c3c`, on RED commit `a47b4f4be`). The not-a-number early return in
`uninstall_absent` (`src-tauri/crates/gamelib-steamlib/src/reconcile.rs`) and its log line are gone: `install_object`
already reads the size through `size_on_disk_bytes`, so a SizeOnDisk that is not a number re-points the entry at the
surviving copy with `install_size` `0 B`, and the push, `done` and the copy-survives notice go out, with one library write.

`write_sites--poll-uninstall-size-not-numeric` stays as recorded and replays as a delta named in
`write_sites/deltas.json`, derived from `write_sites--poll-uninstall-native-survivor` (the test asserts the two have equal
seeds and inputs equal but for `acf.bottle.sizeOnDisk`), with `install_size` replaced by the `0 B` that
`poll_events--edge-03-installed-non-numeric-size-64-char-buildid` recorded, and the library bytes built by
`library_text_after` over the case's recorded file. The old one-log-line assertion on the TS throw gave way to a check that
this case holds the only recorded `reply.threw` in the slice.

RED, before the fix: the replay failed at "write_sites--poll-uninstall-size-not-numeric: entry", the owner leaving the
entry on `/fake/steam/steamapps/common/TestGame` at `1 MiB`.

The TS file this todo names, `src/backend/storeManagers/steam/library/uninstallPolling.ts`, holds no branch any more: since Phase 89 `pollUninstallOnce` only awaits `steamlibUninstallObserve`, so its change is its doc comment (docs commit `d662aff28`). `gamelib-steampoll`'s uninstall loop was left as it is: its notice title comes from the poll's cached title, set from the entry when the uninstall started.

Evidence (run on Windows, `-j 2`). Before this task the whole `gamelib-steamlib` crate was 156 passed, 0 failed, with `golden_write_sites` 3 passed; after it, 158 passed, 0 failed, with `golden_write_sites` 5 passed and `golden write_sites(uninstall): compared 11`. Pinned clippy (1.99.1) shows 0 warnings in `gamelib-steamlib` before and after, and `cargo fmt --check` is clean. The 24 recordings and `MANIFEST.json` are unchanged: `write_sites/deltas.json` is the only golden path in the task's commits. The two source-gate jest suites (`steamLibPortComplete`, `steamLibShimSchedule`) are 104 passed before and after the doc-comment change.
