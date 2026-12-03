---
created: 2026-12-03T12:00:00.000Z
title: "Steam native uninstall reports a part-way delete failure as a quiet refusal while files are gone"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs (remove_native_install_directly)
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs (remove_copy)
severity: major
platform: any
ready: code
---

## Problem

Rust `remove_copy` can delete part of the install folder and then answer `{status: 'refused', reason: 'remove failed'}`.
`removeNativeInstallDirectly` treats every `refused` the same: `Refused to uninstall: remove failed for appId <id>`,
`refused: true`, a bare `gameStatusUpdate done`, and no notice. The user sees the tile settle as if nothing happened while
files are already gone. `failUninstall` (the `uninstall-failed` notice and `failed: true`) exists for exactly this case, but
only a thrown error reaches it.

Recorded by the 90.1-08 oracle (`uninstall--gamelib-remove-failed-part-way`, which records one removed file under a
refusal) and copied as recorded by 90.1-13 (`delete.rs` `remove_native_install_directly`) (D-18).

## Fix

Have `remove_copy` answer a distinct status for a delete that started and failed (for example `failed`), and map it to
`fail_uninstall` in `remove_native_install_directly`, so the user gets the retry notice and the caller keeps state. Re-record
the case.
