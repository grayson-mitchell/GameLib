---
created: 2026-11-28T00:00:00.000Z
title: 'The macOS installdir case fold ignores Unicode normalization, so an NFC and an NFD name are not seen as one folder'
area: steam
severity: medium
platform: macos
ready: code
found_by: 'Phase 80 re-review (80-REVIEW.md IN-04), carried by Phase 89 D-07'
files:
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
---

## Problem

80-REVIEW.md IN-04 (acf_copies.rs:118-122 at review time, `same_installdir` now): APFS and HFS+ are
normalization-insensitive as well as case-insensitive. An `installdir` of `Café` in NFC and one in NFD are one directory
on disk, but `to_lowercase` compares them as different, so the shared-folder conflict is missed and the removal deletes
the other app's files. The result gates a recursive delete, which is why this is medium though installdirs are almost
always ASCII.

Phase 89 D-09 does not retire it: the outbox deletion touches `outbox.rs`, not this comparison.

## Fix

Compare `canonicalize(common/<a>)` against `canonicalize(common/<b>)` when both exist, or treat any non-ASCII pair whose
ASCII-folded forms differ only in non-ASCII bytes as a conflict (the safe direction). Add a macOS test with `Caf\u{e9}`
against `Cafe\u{301}`.
