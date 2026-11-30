---
created: 2026-11-25T00:00:00.000Z
title: "readOverlayTarGz accepts an entry smaller than its pinned size; only the installer's later verify catches it"
area: backend
severity: minor
platform: any
ready: code
files:
  - src/backend/knownFixOverlayArchive.ts
  - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/overlay_archive/expected/entry-smaller-than-the-pinned-size-is-accepted/result.json
---

## Problem

`readOverlayTarGz(archive, expected, cap)` takes the pinned size of each path as an upper bound:
`if (size > want) throw 'entry larger than expected'`. An entry that is smaller, including an empty one,
is accepted and returned as is. The strict reader's own doc says it "accepts nothing but regular files
whose paths are exactly the expected set", and a reader of the name would expect the sizes to be exact too.

## Why it is minor

The only caller, `installOnce` in `knownFixOverlayInstall.ts`, writes the files into a temp dir and runs
`verifyInstalledOverlay`, which compares every file's size and sha256 to the catalogue pin before the
rename, so a short entry never reaches the overlays folder. It is a latent trap for a second caller of the
reader, not a live defect.

## Recorded, not fixed (D-20)

Phase 88 plan 06 records the behaviour as the golden
`overlay_archive/expected/entry-smaller-than-the-pinned-size-is-accepted` (two entries, 3 bytes and 0
bytes against a pin of 5, both accepted). The Rust reader (88-10) replays it as recorded. Making the
reader exact is a separate decision with its own golden diff.

## Resolution (quick 261129-cn4, 2026-11-29)

**Cause.** The pin was used as an upper bound. The Rust port (88-10) kept that on purpose (D-20), and the 88-06 golden
recorded it.

**Decision.** Exact sizes. Every caller passes exact sizes, so no archive that installs today is refused:
`install.rs` `stage()` and `steamclientLayerInstall.ts` pass the catalogue `f.size`, `meta/buildOverlayArchive.ts`
passes the catalogue `f.size` (after checking `data.length === f.size`), and `meta/buildSteamClientLayerArchive.ts`
and `meta/__tests__/steamclientLayerNotice.test.ts` pass `f.data.length`. A short entry is now stopped in the reader
instead of at the installer's verify, which stays because it also checks sha256.

**Change.** The `size < want` refusal, with the text `overlay archive: entry smaller than expected: <name>`, in
`overlay/archive.rs` and in the TS twin `launchrust/knownFixTwins.ts`. Both sit after the larger-than check and before
the truncated-data check, so the two readers apply their checks in the same order. The Rust doc comment was rewritten,
and the twin header now names the change.

**Golden.** `overlay_archive` still holds 25 cases. The case was renamed from `entry-smaller-than-the-pinned-size-is-accepted`
to `entry-smaller-than-the-pinned-size-is-refused` and both of its steps were re-recorded by hand as refusals (the 88-06
oracle that recorded the slice is deleted). The `deltas.json` entry was rewritten, the closed set of refusals in
`golden_overlay_archive.rs` gained the message, and the other 24 cases are byte-unchanged. `knownFixOverlay.cases.ts`
names the renamed case, so the case-list module and the JSON stay in step.

**Files.** `src/backend/knownFixOverlayArchive.ts`, named in `files:`, was deleted by the Rust port. The reader now
lives in `src-tauri/crates/gamelib-knownfix/src/overlay/archive.rs`, and the golden path in `files:` has moved to the
`-is-refused` folder.

**Checks.** On the Windows host, after commits `47a06cac6` and `6a8962c4b`: the whole `gamelib-knownfix` and
`gamelib-knownfix-cli` run is green and equal to the pre-edit baseline (`golden_overlay_archive` 4 passed over 25
cases), `gamelib-launch` and `gamelib-launch-cli` green, `cargo fmt --check` and clippy clean, `pnpm codecheck`,
prettier and eslint clean on the two TS files. The TS twin's replay of `golden/overlay_archive` and
`golden/overlay_install` passed on a temporary un-skipped copy of `knownFixTwins.vectors.test.ts`; the real file is
`describeSkipOnWindows`, so its replay is still owed to the ubuntu CI leg, as are the unix-gated arms of
`golden_overlay_install.rs` and `golden_fetcher.rs`.
