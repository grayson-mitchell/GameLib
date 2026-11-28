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
