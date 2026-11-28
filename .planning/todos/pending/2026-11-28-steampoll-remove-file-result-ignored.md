---
created: 2026-11-28T00:00:00.000Z
title: 'remove_copy ignores the result of remove_file on the manifest, so a failed delete reports Removed'
area: steam
severity: minor
platform: any
ready: code
found_by: 'Phase 80 re-review (80-REVIEW.md A-IN-01), carried by Phase 89 D-09'
files:
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
---

## Problem

80-REVIEW.md lists A-IN-01 as "Not fixed": `let _ = remove_file(&manifest_path)` is unchanged (acf_copies.rs:364, 383 at
review time; now :395 on the shared-folder path and :414 on the full-removal path). If the manifest delete fails
(permissions, a held handle on Windows), `remove_copy` still returns `Removed` and logs "removed", while the
`appmanifest_<id>.acf` stays on disk and the next scan reports the app installed again.

## Fix

Check the result of both calls. On error return `refused(source, "manifest remove failed")` (or the nearest existing
refusal reason) and log the error text. Add a test with a read-only `steamapps` directory (unix) so the delete fails.
