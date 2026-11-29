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
