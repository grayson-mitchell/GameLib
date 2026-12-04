---
created: 2026-11-29T12:00:00.000Z
title: "refreshInstallState throws on a manifest whose SizeOnDisk is not a number and skips every entry after it"
area: steam-library
severity: minor
platform: any
ready: blocked
files:
  - src/backend/storeManagers/steam/library/refresh.ts
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
---

## Problem

`refreshInstallState` formats the size with `getFileSize(Number(installedData.sizeOnDisk))`, which throws `TypeError: Invalid
number` for a `SizeOnDisk` that is not numeric. The throw is not caught inside the loop, so the entries after the first
such game keep their old badges until the manifest is fixed. The install poll's handler coerces the same value to 0 bytes
(`sizeOnDiskBytes`), so a game installed through a poll is fine and the same game found by the focus diff aborts the pass.

No recorded golden has such a manifest (`write_sites--poll-uninstall-size-not-numeric` is the uninstall poll's own throw).

## Not copied (D-10)

`Owner::reconcile` coerces (`install_size: "0 B"`), as the poll does: a corrupt manifest must still move install state
(D-08). Delta `reconcile-coerces-a-non-numeric-size` in `golden/reconcile/deltas.json` names it. The TS keeps the abort
until Phase 90 deletes `refreshInstallState` and calls the owner; `ready: blocked` until then.

## Resolution (quick 261204-qz4, 2026-12-04)

Closed 2026-12-04 by quick 261204-qz4, by the user's decision, rather than re-triaged.

- **The TS abort is gone.** `src/backend/storeManagers/steam/library/refresh.ts` was deleted in `7fcd36862` (90-18),
  and `refreshInstallState` in `installReconcile.ts` now calls `steamlibReconcile`, the Rust owner (the call came in
  `224b89398`, 89-17). No TypeScript formats a manifest's size on that path any more.
- **The Rust port's copy of the throw is removed.** The 90-10 Refresh inputs builder (`gamelib-steamsvc`
  `refresh_inputs.rs`) carried the TS `filesize` throw as `InputsError::SizeOnDisk`, so one manifest whose SizeOnDisk
  was not a number failed the whole Refresh. `5c50a3daf` removes it: the install record leaves `installSize` out and
  the assembler writes no `install_size`.
- **One rule at every site.** An unreadable size now leaves `install_size` absent everywhere, `Owner::reconcile`
  included (`74a5a8b80`), while install state still moves (D-08). The delta this todo named is renamed to
  `reconcile-withholds-an-unreadable-size`. The full record is in the Resolution of
  `2026-11-29-steam-install-event-records-an-empty-or-non-numeric-size-as-zero-bytes.md`.
