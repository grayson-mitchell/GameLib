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

## Resolution (2026-12-03)

Closed by quick 261203-7g0 (commits 18eb9d32e, c6e1fe441).

- Both manifest deletes in `remove_copy` are checked through a new `remove_manifest`. Any error but NotFound answers
  `Refused { reason: "manifest remove failed", delete_failed: true }` (wire name `deleteFailed`), and the log line
  carries the appId, the source and the OS error text, no path.
- NotFound counts as removed: the manifest was read a moment earlier in the same call, so "gone now" is the state the
  caller asked for, and it is the TS `rmSync(path, { force: true })` rule. The folder delete beside it already treats
  NotFound the same way. The in-module test `a_manifest_that_is_already_gone_counts_as_removed` pins it, and was checked
  by mutation (drop the NotFound arm, the test fails).
- The order stays folder first, manifest last, so a refusal leaves a manifest a retry can use. Both new refusal tests
  retry after the block is lifted and the second call finishes the removal, though the game folder is already gone.
- The real effect was wider than the todo says: a native uninstall left the tile on "Uninstalling" and cleaned up
  settings for a game still listed as installed. Reporting a plain refusal would have been silent after the files were
  gone, so `deleteFailed` routes it to the existing "Couldn't finish uninstalling" notice (`failUninstall`, settings and
  pending-adoption record kept, nothing polled). The older `remove failed` refusal (folder delete stopped part way)
  carries the flag too and goes the same way, which restores what the TS did before the Phase 80 port.
- The other two callers (`removeAllCopies`, `removeDemotedNativeOrphan`) were traced and needed no change: the first
  counts the refusal and offers Retry, the second logs it and goes on.
- The todo's read-only `steamapps` test works on unix only: a read-only attribute does not stop `remove_file` on
  Windows. There the tests hold the file open with read and write sharing but not delete sharing (os error 32). RED at
  HEAD, with the helper in place: the full-removal test got `Removed` with `manifest_only: false` and the
  shared-installdir test got `Removed` with `manifest_only: true` (24 passed, 2 failed). After: `acf_copies` 26 passed,
  the lib 1 passed (was 23 and 0). `acf_copies_security` is unedited and green (22). jest: the five touched suites went
  from 757 to 759 passed, with the two new cases RED before the TS edits.
- Run on this Windows host: the Rust tests above, `cargo +1.99.1 clippy -p gamelib-steampoll --all-targets -D warnings`
  and `cargo fmt --check` clean, `pnpm codecheck`, `pnpm lint`, scoped prettier. The unix arm of the helper (read-only
  parent directory) type-checks here with the `cfg` removed but was NOT run; it is owed to the macos-latest and
  ubuntu-latest legs of `rust-test.yml`. Seven tests in four other targets of the crate and its CLI (`adoption`,
  `dispatch`, `cli`, `frozen_parity`) were already red at HEAD on this host and are unchanged.
