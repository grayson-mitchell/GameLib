---
created: 2026-11-25T00:00:00.000Z
title: "The hostile-archive install test builds a header with no ustar magic, so it never reaches the ../x path check it names"
area: testing
severity: minor
platform: any
ready: code
files:
  - src/backend/__tests__/knownFixOverlayInstall.test.ts
  - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/overlay_install/expected/outcome-hostile-archive-with-a-real-dotdot-entry/events.json
---

## Problem

`refuses a hostile archive whose sha matches the pin` builds its tar header with
`h.write('0ustar\0' + '00', 156, 'ascii')`, which writes the typeflag, the magic and the version
contiguously from offset 156. The reader looks for the magic at offset 257, finds zeros and refuses the
entry with `not a POSIX ustar entry`, before it ever reads the `../x` name. The test passes, and the
`existsSync(join(root, '..', 'x'))` probe passes, but the zip-slip path check (`".." path segment`) is not
what stops the archive in that test.

## Why it is minor

The path check itself is covered by `knownFixOverlayArchive.test.ts` (`rejects %s`, `dotdot segment`), so the
traversal defence is tested; only the install-level test of it is weaker than its title says.

## Recorded, not fixed (D-20)

Phase 88 plan 06 records the test as found (`knownFixOverlayInstall--...refuses-a-hostile-archive-whose-sha-matches-the-pin`,
warning `not a POSIX ustar entry`) and adds `outcome-hostile-archive-with-a-real-dotdot-entry`, which uses a
well-formed header and is refused with `".." path segment: ../x`. Fixing the TS test is a separate change.

## Resolution (2026-11-29)

Closed by quick 261129-cn5 (commit b9ad6ff75).

- The TS test was deleted in 88-16 (`df37a5534`). The defect lived on in the Rust golden case that carries its title,
  `knownFixOverlayInstall--ensureoverlayinstalled-refuses-a-hostile-archive-whose-sha-matches-the-pin`. That case now
  installs a well-formed ustar archive whose one entry is `../x`, and it is refused by `".." path segment: ../x`, as its
  title says.
- The magic-less archive is the case `outcome-hostile-archive-without-ustar-magic`, which replaces the redundant
  `outcome-hostile-archive-with-a-real-dotdot-entry` (the fixed titled case now duplicates it). The count stays 41
  (18 install, 23 env), so MANIFEST.json, `OVERLAY_INSTALL_FLOOR` and the split test are unchanged. `knownFixOverlay.cases.ts`
  lists the same two cases (commit 977ae0518).
- Two new cross-platform tests in `golden_overlay_install.rs`: `each_hostile_case_is_refused_by_the_check_it_is_named_for`
  runs the real `read_overlay_tar_gz` over each hostile case's pinned archive and requires the case's expected
  events.json to carry that exact error; `every_case_has_an_expected_folder_of_its_own_id` guards the swap. RED at HEAD on
  the Windows host: the titled case's reader error was `not a POSIX ustar entry`, not `".." path segment: ../x`. GREEN
  after the fix: `golden_overlay_install` 8 passed (was 6), the whole `gamelib-knownfix` crate 106 passed (was 104), clippy 0
  warnings, `cargo fmt --check` clean.
- The golden was edited by hand, because the TS recorder is gone. The titled case's events.json and result.json are
  byte-identical to the retired dotdot case's, which the unix replay already passed; the new case's files are the titled
  case's old files with only the fixture kind renamed (`hostile-no-magic`). `deltas.json` records why in
  `hostile-archive-reaches-the-path-check`.
- Owed to CI: `every_install_golden_replays` (`#[cfg(unix)]`) on the ubuntu and macos legs of rust-test.yml, and
  `knownFixTwins.vectors.test.ts` (skipped on win32) on test.yml ubuntu.
