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
