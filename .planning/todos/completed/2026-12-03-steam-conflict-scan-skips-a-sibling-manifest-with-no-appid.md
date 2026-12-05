---
created: 2026-12-03T00:00:00.000Z
title: 'The installdir conflict scan drops a sibling manifest that has no appid, so remove_copy deletes the folder it shares'
area: steam
severity: minor
platform: any
ready: code
found_by: 'quick 261203-a4m'
files:
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
---

## Problem

`find_other_manifests_with_installdir` finds a sibling manifest in the same folder and then drops it when its `appid` is
missing or empty, so `remove_copy` goes on to delete the folder. Measured on Windows at planning: a parseable
`appmanifest_11.acf` with `installdir` `Studio` and no `appid` does not stop a full removal of `Studio`. Every other
unreadable case in that function counts as a conflict, and this result gates a recursive delete.

Steam does not write such a manifest, hence minor.

## Fix

Report `<unknown>` (`UNKNOWN_CONFLICT`) for it, with a test. Decide separately about a second manifest file that carries the
app's own id, which the scan skips on purpose.

## Resolution (2026-12-03)

Closed by quick 261203-ci0 (commit 6e12c16f9).

- `find_other_manifests_with_installdir` now reports a sibling that names this folder but has no `appid`, or an empty one, as
  `<unknown>`. It is listed once however many there are, and also when an unreadable file added it first. Every caller tests
  the list for non-empty, so `remove_copy` and the two TS callers keep the folder and remove the manifest only.
- RED at HEAD: `sibling_without_an_appid_in_the_same_folder_is_an_unknown_conflict` (a missing `appid` line, then an empty
  value; `acf_copies` 28 passed, 1 failed), failing with `left: []`, `right: ["<unknown>"]`. After: `acf_copies` 29 passed,
  `acf_copies_security` 28. A control (`sibling_without_an_appid_in_another_folder_is_not_a_conflict`) shows a sibling
  without an appid that names another folder still allows a full removal.
- The open decision is settled as "keep the skip": a second file that carries the app's own id (a hand-made
  `appmanifest_63000 - Copy.acf`) describes the app being removed, so its folder is the right one to delete. Pinned by
  `second_manifest_with_the_apps_own_id_is_not_a_conflict`. Mutation check: dropping the own-id test makes that test, and
  only that one, fail. The doc comment on the function says so.
- Correction to the todo: "every other unreadable case counts as a conflict" is not quite true. A sibling with no
  `installdir` KEY is skipped too, and was before this change (`"installdir" ""` is a conflict). It names no folder, so it
  is no evidence about this one, and reporting it would make every uninstall in that library manifest-only. Left alone, and
  the doc comment names it.
