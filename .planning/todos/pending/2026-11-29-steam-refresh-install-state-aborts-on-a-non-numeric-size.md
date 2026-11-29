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
