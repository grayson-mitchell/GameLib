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

## Resolution 2026-12-06

Fixed in Phase 90.3 plan 04. When `steamlib_uninstall_observe` fails once after the files went, `remove_native_install_directly` waits `OBSERVE_RETRY_DELAY` (250 ms, through `ctx.sleeper`) and calls it once more. A retry that succeeds answers ok with no notice; two failures keep the `failed` answer and the retry notice. Pinned by `an_observe_that_fails_once_then_succeeds_answers_ok_with_no_notice` and the amended `observe-rejected-fails` golden.
