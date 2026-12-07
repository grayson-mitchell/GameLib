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

## Resolution (2026-12-03)

Closed by quick 261203-ci0 (commit 8da9b2aa6).

- The running scan now compares with the same rule as the conflict scan: `acf_copies::same_installdir` is crate-visible and
  takes the platform rule as an argument (`insensitive`, NFC then lowercase through `fold_key`). The conflict scan passes
  the host's rule as before; the running scan always passes the folding one. No second copy of the compare.
- The todo's literal fix would have failed on Linux: `same_installdir` took its rule from the host and is exact there, so
  the existing `installdir_matches_case_insensitively` (no cfg) and the new test would both have gone red on the ubuntu leg of
  `rust-test.yml`. Mutation check: passing `false` in the running scan fails exactly those two tests.
- RED at HEAD: `installdir_matches_in_another_unicode_form_or_case` (`running_scan` 13 passed, 1 failed): `Caf\u{e9}` in the
  manifest against `Cafe\u{301}` on disk read 0, and the reverse and `CAF\u{c9}` against `Caf\u{e9}` read 0 too. After:
  `running_scan` 14 passed, with a control that `Caf\u{e9}` against `Cafe` still reads 0.
- The scan is on demand, not on a poll: `RunningPoll::for_platform` is registry-only on purpose, and only the op
  `steampoll_read_running_app_id` scans, on macOS, when the registry reads 0. The compare sees folder names under `common/`,
  not process paths. Cost, measured at planning time in a release build: 3 running-game folders against 500 manifests that all
  miss is 1.4 ms of compares, against about 45 ms for reading those 500 manifests, which the scan already does. With no process
  under a library's `common/` the compare does not run.
- Still open by design: a name that only the filesystem folds (`ΟΔΟΣ` / `οδοσ`) reads as not running, because the disk-identity
  rule is not applied to this scan.
- Not observed: no real HFS+ or APFS volume was involved, the tests inject paths. The macOS and Linux legs of `rust-test.yml`
  have not been seen run on this change.
