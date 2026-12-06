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

## Resolution 2026-12-06

The code fix already landed in quick 261203-7g0: `remove_native_install_directly` maps a `remove_copy` reply with `deleteFailed` to `fail_uninstall`, so the user gets the `uninstall-failed` retry notice and the caller keeps state (pinned by `tests/merged_quick_ports.rs`). What was still wrong was the golden: `uninstall--gamelib-remove-failed-part-way` recorded the old refusal and replayed green only because its scripted reply carried no `deleteFailed`, with a case-id exemption in the every-refusal-removes-nothing test. Phase 90.3 plan 04 made the golden current (scripted `deleteFailed: true`, answer `failed`, the `uninstall-failed` notice, a `deltas.json` line) and dropped the exemption.
