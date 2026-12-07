---
created: 2026-11-29T18:00:00.000Z
title: "An install event with an empty or non-numeric SizeOnDisk records the install size as 0 B, the same as a real empty install"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/sink.rs
  - src-tauri/crates/gamelib-steamlib/src/groups.rs
found_by: '89-01 recorded it (`poll_events--edge-02-installed-4200-char-path-empty-size-null-buildid`, `edge-03-installed-non-numeric-size-64-char-buildid`); 89-21 filed it.'
---

## Problem

The poll handler coerces an empty or non-numeric `SizeOnDisk` to a size of `0 B`, which is indistinguishable from a real empty install. The Refresh-side diff (`refreshInstallState`) throws on the same input instead (a separate todo) and the uninstall tick does nothing, so three sites disagree about one manifest value.

## Copied, not fixed (D-20)

The owner copies the coercion for the install event; the reconcile coerces too (delta `reconcile-coerces-a-non-numeric-size`).

## Fix

Decide one rule for an unreadable size (an absent `install_size`, or a marker) and apply it at all three sites, with one golden each.

## Resolution (quick 261204-qz4, 2026-12-04)

Closed 2026-12-04 by quick 261204-qz4: `74a5a8b80` (the owner sites, with the RED goldens in `4782b0f09`) and
`5c50a3daf` (the Refresh inputs builder and assembler).

**Decision (D-01, orchestrator default 2026-12-04, because the todo delegates it).**

- An unreadable SizeOnDisk (after trimming whitespace and U+FEFF: empty, not a number, not finite or negative) leaves
  `install_size` absent, never `0 B`.
- A real `0` still records `0 B`.
- Install state still moves (D-08): `is_installed`, `install_path`, `platform` and `version` are written as before.

**Sites, one rule.**

- `groups.rs` `install_object`, which serves the install poll event and the uninstall poll's survivor (`sink.rs`), the
  uninstall tick's survivor and `Owner::reconcile` (`reconcile.rs`), and the dispatch install ops.
  `size_on_disk_bytes` now returns `Option<f64>`, and `install_size` is inserted only for `Some`.
- The Refresh inputs builder (`gamelib-steamsvc` `refresh_inputs.rs`) and the assembler (`gamelib-steamcm`
  `refresh/assemble.rs`). Until now the builder failed the whole Refresh on such a manifest: it carried the TS
  `filesize` throw, copied in 90-10. `AcfInstall.install_size` is `Option<String>` on both sides (skipped when `None`,
  serde default on the way in), and `InputsError::SizeOnDisk` is gone.

**Goldens.**

- poll_events `SIZE_DELTAS` covers edge-02, edge-03 and edge-07. Edge-07 (an empty survivor size) was found while
  planning; the todo named two. Each expectation is the recording with `install_size` removed, after asserting the
  recording held `0 B`, and the library bytes of `library_text_after` over that entry.
- The write_sites size case (`write_sites--poll-uninstall-size-not-numeric`) is now derived from the native survivor
  with the size removed.
- The reconcile delta is renamed to `reconcile-withholds-an-unreadable-size`; its test runs four manifests
  (`not-a-size`, `2048`, empty, `0`) through one Focus pass.

**Frontend: no change.** `GameInfo.install` is `Partial<InstalledInfo>` and the IPC schema key is
`install_size: str().optional()`. `SizeRow` renders an absent value as an empty Size row, as it already does for the
bridge install's `install_size: ''`. `parseInstallSize(undefined)` is `undefined`, as it already was for `'0 B'`.
`gameRequirements.ts` is guarded by truthiness and falls back to the store size, and `UninstallModal` uses `?? ''`.
The only TS change is the `pollUninstallOnce` doc comment in `uninstallPolling.ts`, which said `0 B`.

**Residuals.**

- A missing SizeOnDisk key is still read as `"0"` by all three ACF readers (gamelib-steampoll `acf_state.rs`, the
  reconcile installed map, the steamsvc builder). It is consistent across them and outside D-01's "empty or
  non-numeric".
- `bridge_installed` still writes `install_size: ''` before any ACF exists. That is pinned by
  `write_sites--bridge-installed-*`, and the renderer treats `''` and absent alike.

**Tests.** `gamelib-steamlib`: 175 passed before, 176 after (lib 39 to 40: `an_unreadable_size_is_no_size` replaces
the zero-bytes test, `the_install_object_withholds_an_unreadable_size` is new), `golden poll_events: compared 62 floor
62`. `gamelib-steamsvc`: 173 passed before and after (the size test and unit test are replaced one for one; every
refresh golden replays unchanged). `gamelib-steamcm --lib`: 306 passed and 3 ignored before, 307 and 3 after. Clippy
warnings: 0 before and after for all three crates; scoped rustfmt is clean.
