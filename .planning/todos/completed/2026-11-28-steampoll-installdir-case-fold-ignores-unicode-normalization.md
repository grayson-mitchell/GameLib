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

## Resolution (2026-12-03)

Closed by quick 261203-a4m (commit 7745d87f4).

- Both fixes the todo offers are used, because neither alone is enough. The name rule: `same_installdir` compares
  `gamelib_safety::safe_path::fold_key` (NFC, then lowercase), insensitive on macOS and Windows and exact elsewhere. The
  disk rule: the app's own folder and each sibling's folder are looked up under `common/`, and if they are one directory
  (`(dev, ino)` on unix, the canonical path elsewhere) the sibling is a conflict whatever the names look like. Names
  cannot settle it, because case folding differs per filesystem: NTFS treats `ΟΔΟΣ` and `οδοσ` as one folder and
  `to_lowercase` does not.
- The defect also lost files on Windows, not only on macOS. RED at HEAD on this host (`acf_copies_security` 22 passed, 4
  failed): the Unicode pair, the Greek pair (one directory on NTFS), a sibling that is a junction to the folder, and a
  sibling name of 300 characters all ended in a full removal. At planning the 8.3 alias `STUDIO~1` was measured to do the
  same. After: 26 passed.
- No package was added: `gamelib-steampoll` gained path dependencies on `gamelib-safety` (and `gamelib-testutil` for
  tests), and `Cargo.lock` gained exactly those two lines. `unicode-normalization` was already resolved.
- A folder that is not there (`NotFound`, which on Windows also covers a dangling junction or a missing drive) is no
  conflict, so an ordinary uninstall still deletes. Any other lookup failure is a conflict, since the answer gates a
  recursive delete. A false conflict costs wasted space (manifest removed, folder left). The one the name rule adds: NTFS
  keeps an NFC and an NFD folder apart, so such a pair is reported as shared there. That is the safe direction and the
  pair does not occur in practice.
- Mutation checks: `may_be_one_folder` forced to false fails the disk, linked and lookup tests and not the Unicode one;
  `same_installdir` back on `to_lowercase` fails only the Unicode test.
- The two TS callers (`cancelDelete.ts`, `uninstallBottleGameDirectly`) reach the same Rust function through
  `findOtherManifestsWithInstalldir` and are fixed by it. The stale "case-sensitive and exact" doc of that function in
  `acfState.ts` is corrected.
- Run on this Windows host: `acf_copies_security` 26 passed, `acf_copies` 26, clippy `-D warnings` and `cargo fmt
  --check` clean, `cargoFeatures` and `steamPollsPortComplete` jest suites 44 passed. NOT run here, owed to the
  macos-latest and ubuntu-latest legs of `rust-test.yml`: the macOS test the todo asks for
  (`keeps_shared_dir_when_names_differ_only_in_unicode_form`), the Linux `unicode_form_is_distinct_on_linux`, and the
  `cfg(unix)` `dev`/`ino` arm of `folder_id` with the every-OS tests over it. That arm was not compiled here (the only
  installed target is `x86_64-pc-windows-msvc`).
