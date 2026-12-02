---
created: 2026-11-28T00:00:00.000Z
title: 'guard_install_root tests canon_root.parent().is_some(), which is always true after starts_with(common)'
area: steam
severity: minor
platform: any
ready: code
found_by: 'Phase 80 re-review (80-REVIEW.md A-IN-02), carried by Phase 89 D-09'
files:
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
---

## Problem

80-REVIEW.md lists A-IN-02 as "Not fixed": `canon_root.parent().is_some()` is dead (acf_copies.rs:285 at review time; now
:317). `canon_root.starts_with(canon_steamapps.join("common"))` is true for `common` itself, which has a parent, and for
anything below it, so the second operand never changes the answer. The check reads as though it refuses the `common`
directory itself, but it does not: `common` itself passes.

## Fix

Replace it with the check the line means: `canon_root != canon_steamapps.join("common")`, so the `common` folder is
refused. Add a `guard_install_root` case for an install root equal to `steamapps/common` (the existing dot-segment
installdir test only reaches it through `top_level_segment`).

## Resolution (2026-12-03)

Closed by quick 261203-a4m (commit 380d21cab).

- The dead operand is replaced by the check it meant: `guard_install_root` binds `canon_common =
  canonicalize(steamapps_dir).join("common")` once and accepts only `canon_root.starts_with(&canon_common) &&
  canon_root != canon_common`, so the root must be strictly inside `common`. `common` is still not canonicalized itself,
  which would follow a link there and move the trust root. The doc comment says "strictly inside".
- RED at HEAD: `guard_refuses_the_common_folder_itself` (every OS, with a `common/Hoard` control that must stay `Ok`) and
  the Windows-only `refuses_installdir_that_win32_reads_as_the_common_folder` (26 passed, 2 failed).
- The gap was reachable from `remove_copy` on Windows, which the todo does not say: Win32 resolves `common\...` and
  `common\ ` to `common`, `installdir_shape` calls both one plain folder, and the guard answered `Ok`. Only the conflict
  scan, which cannot reduce them to a folder, stood between such a manifest and `remove_dir_all` on the whole library. At
  HEAD the test saw `Removed { manifest_only: true }` and the manifest gone. After: both are `Refused` with
  `delete_failed: false`, the library file and the manifest untouched.
- After: `acf_copies_security` 28 passed, `acf_copies` 26. The crate and its CLI fail only the 7 tests that also failed
  at the base commit on this host (`adoption`, `dispatch`, `cli`, `frozen_parity` targets), 24 ok lines as before.
  clippy `-D warnings` and `cargo fmt --check` clean.
