---
phase: quick-261129-cn4
plan: 01
subsystem: gamelib-knownfix overlay archive reader
tags: [rust, overlay-archive, golden, todo]
status: complete
commits: 3
plan_head_before: b940911cbf9abf79a689fcc6381d92a750eb088f
plan_head_after: 2b9d47fbf
key-files:
  modified:
    - src-tauri/crates/gamelib-knownfix/src/overlay/archive.rs
    - src-tauri/crates/gamelib-knownfix/tests/golden_overlay_archive.rs
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/overlay_archive/cases.json
    - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/overlay_archive/deltas.json
    - src/backend/launchrust/knownFixTwins.ts
    - src/backend/__tests__/oracle/knownFixOverlay.cases.ts
  renamed:
    - golden/overlay_archive/expected/entry-smaller-than-the-pinned-size-is-accepted -> ...-is-refused (result.json re-recorded)
  moved:
    - .planning/todos/pending -> completed (2026-11-25-overlay-archive-reader-accepts-an-entry-smaller-than-its-pin.md)
---

# Phase quick-261129-cn4 Plan 01: Exact-size overlay archive reader Summary

The strict overlay archive reader (Rust `read_overlay_tar_gz` and its TS twin `readOverlayTarGz`) now refuses an entry smaller than its pinned size, an empty one included, with `overlay archive: entry smaller than expected: <name>`; the todo is closed.

## Commits

- `47a06cac6` fix(quick-261129-cn4): the overlay archive reader refuses an entry smaller than its pin (Rust reader, golden rename and re-record, closed-set message, deltas.json)
- `6a8962c4b` fix(quick-261129-cn4): the TS overlay archive twin refuses an entry smaller than its pin (twin, twin header, case-list module)
- `2b9d47fbf` docs(todo): close the overlay archive short-entry todo

## For sibling 261129-cn5

**Reader check order in `read_overlay_tar_gz` (`overlay/archive.rs`) and `readOverlayTarGz` (`knownFixTwins.ts`) at HEAD**, per entry: header checksum, ustar magic/version (`ustar\0` + `00`), typeflag `0`, empty ustar prefix, path shape (`check_path`), size field parse, expected-path lookup (`unexpected path`), duplicate path, `size > want` (`entry larger than expected`), **`size < want` (`entry smaller than expected`, NEW)**, then truncated data. After the loop: `missing expected path`. So magic, then path, then size (larger, then smaller), then truncation. The new check sits directly after the larger-than check, in both readers.

**What changed in `src/backend/__tests__/oracle/knownFixOverlay.cases.ts`:** exactly one line: the first argument of the smaller-entry `named(...)` call in `buildArchiveCases` went from `'entry-smaller-than-the-pinned-size-is-accepted'` to `'entry-smaller-than-the-pinned-size-is-refused'`. The two `readStep` calls are unchanged. `buildInstallCases` and the module header are untouched.

Other golden/file changes cn5 may meet: `golden/overlay_archive` has 25 cases (same count); `cases.json` has the one id renamed; `knownFixTwins.ts` header gained a 3-line sentence naming the cn4 change (placed after cn3's `readFixesFileWithin` sentence).

## Verification

Run here (Windows):
- Baseline before edit and after: `cargo test -p gamelib-knownfix -p gamelib-knownfix-cli --no-fail-fast` all green and identical counts (lib 58, golden_overlay_archive 4, golden_overlay_install 6, golden_fetcher 5, reader 7, cli 9, etc.). RED confirmed first: only `every_overlay_archive_golden_replays` failed on the renamed case.
- `gamelib-launch` and `gamelib-launch-cli` (consumers of the crate): all green.
- `cargo fmt --check` clean; `cargo clippy -p gamelib-knownfix --all-targets` no warnings.
- Structural golden check: new folder present, old absent, 2 refusal steps with no `files`, 25 expected folders, 25 cases.
- `pnpm codecheck` clean; prettier and eslint clean on the two TS files; `pnpm planning-gates` 12/12 pass.
- Jest: `knownFixTwins.vectors.test.ts` (skipped on win32), `engineWineShimSchedule`, `launchPortComplete` pass. Two failures, both unrelated Windows-only: `steamclientLayerNotice.test.ts` "agrees with the wave-1 staging helpers" (backslash path separator) and `steamclientLayerInstall.test.ts` "downloads, signs off, installs and reports ok" (directory mode 0o700 vs Windows 0o666 mask). Their causes do not touch the reader; I did not re-run them on the stashed pre-edit tree (they fail on path separator/mode assertions evident from the messages).
- Extra check: a temporary copy of `knownFixTwins.vectors.test.ts` with the Windows skip removed (deleted afterwards, not committed): 266 passed, 7 failed, all 7 in `golden/launch_overrides` (symlink/backslash, Windows only, unrelated). The `overlay_archive` and `overlay_install` twin replays all passed, so the twin answers the re-recorded golden.
- Callers re-checked: all five (`install.rs` stage, `steamclientLayerInstall.ts`, `meta/buildOverlayArchive.ts`, `meta/buildSteamClientLayerArchive.ts`, `steamclientLayerNotice.test.ts`) pass exact sizes. No valid archive is newly refused.

Owed to CI (ubuntu): the real `knownFixTwins.vectors.test.ts` replay of the twin; the unix-gated arms of `golden_overlay_install.rs` and `golden_fetcher.rs`; ubuntu jest legs.

## Deviations from Plan

None. Plan executed as written. The Windows jest failures above are out of scope and pre-existing in kind (path separator, file mode). Stash-based pre-edit re-run was not done; the failure messages identify Windows-only causes.

## Known Stubs

None.

## Self-Check: PASSED

Commits `47a06cac6`, `6a8962c4b`, `2b9d47fbf` exist on main; the completed todo exists with its Resolution section and no copy remains in pending/.
