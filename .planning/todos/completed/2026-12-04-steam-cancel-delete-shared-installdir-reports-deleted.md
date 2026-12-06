---
created: 2026-12-04T14:00:00.000Z
title: "Steam cancel-delete over a shared installdir answers deleted while the directory stays on disk"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/cancel_delete.rs (delete_cancelled_install)
severity: minor
platform: any
ready: code
---

## Problem

When another app's manifest names the same installdir, cancel-delete keeps `common/<installdir>` (correctly: it is
shared) and removes only this app's manifest and its `.tmp`. The answer is still `{ status: 'deleted' }` with no field
saying the directory was kept, so the caller cannot tell the user that the files are still there.

The TypeScript did the same (`resume_cancel--cancel-delete-shared-installdir-keeps-tree`, recorded by the 90.1-05
oracle). 90.1-16 copied it (D-18).

## Fix

Add a `keptSharedDirectory: true` (or similar) member to the deleted answer when the tree was kept, and have the
renderer's Delete Files toast say the folder is shared with another game. Re-record the golden case.

## Resolution 2026-12-06: fixed in 90.3-05 (D-04)

A shared installdir still keeps its tree and loses only this app's manifest, but `steaminstall_delete_cancelled` now
answers `{ status: 'deleted', keptSharedDirectory: true }`. `parseCancelDeleteReply` carries the member only when it is
exactly `true`, and `deleteCancelledSteamInstall` in `downloadqueue.ts` shows a toast (game title, "Download removed. Its
folder was kept because another Steam game uses it.") through the existing `notify` path. The shared-installdir golden is
re-recorded with a `deltas.json` line. Commit dcd0d717b.
