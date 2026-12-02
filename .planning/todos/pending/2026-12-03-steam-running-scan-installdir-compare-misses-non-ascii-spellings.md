---
created: 2026-12-03T00:00:00.000Z
title: 'The macOS running-game scan compares installdir with eq_ignore_ascii_case, so a non-ASCII name in another case or Unicode form is not matched'
area: steam
severity: minor
platform: macos
ready: code
found_by: 'quick 261203-a4m'
files:
  - src-tauri/crates/gamelib-steampoll/src/running_scan.rs
---

## Problem

`app_id_from_exe_paths` in `running_scan.rs` compares the on-disk folder name of a running process's executable with the
manifest's `installdir` by `eq_ignore_ascii_case`. A name that differs in non-ASCII case, or in Unicode normalization form
(HFS+ stores names decomposed, so `Cafe\u{301}` on disk against `Caf\u{e9}` in the manifest), is not matched, and that game
reads as not running. The strict uninstall check and restart-on-Play use this answer.

Found by reading while fixing the uninstall conflict scan, not reproduced.

## Fix

Use the `same_installdir` rule from `acf_copies.rs` (NFC then case through `gamelib_safety::safe_path::fold_key`, insensitive
on macOS and Windows), with a test for `Caf\u{e9}` against `Cafe\u{301}`. It runs on any OS because the paths are injected.
