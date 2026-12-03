---
created: 2026-12-03T12:00:00.000Z
title: "Steam native uninstall whose completion tick fails leaves the library saying installed after the files are gone"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs (remove_native_install_directly)
severity: minor
platform: any
ready: code
---

## Problem

When `steamlib_uninstall_observe` rejects after `remove_copy` removed the install, the op answers `failed` with the
`uninstall-failed` notice, but the library entry stays `is_installed: true` until a later reconcile notices the
manifest is gone.

Recorded by the 90.1-08 oracle (`uninstall--gamelib-observe-rejected-fails`) and copied as recorded by 90.1-13 (D-18).

## Fix

Retry the observe once, or ask the owner for a reconcile of this app, before answering `failed`; or word the notice so
it says the files were removed and the list will catch up. Re-record the case.
