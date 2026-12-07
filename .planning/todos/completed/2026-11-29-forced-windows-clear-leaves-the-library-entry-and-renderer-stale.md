---
created: 2026-11-29T18:00:00.000Z
title: "Clearing forcedWindowsViaBottle writes steam_metadata only, so the library entry and the renderer keep the stale forced-Windows state"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steamlib/src/metadata.rs
found_by: '89-01 recorded it (`forcedWindowsViaBottleCleared-*`); 89-21 filed it.'
---

## Problem

`forcedWindowsViaBottleCleared` and a confirmed-absent bottle or bridge uninstall tick clear the flag in `steam_metadata` and touch nothing else: the library entry, `steam_library.json` and the renderer are not updated or pushed, so a stale forced-Windows state can stay visible until the next Refresh.

## Copied, not fixed (D-20)

`Owner::clear_forced_windows` sets the sub-key to `false` through `set_metadata_subkey` and pushes nothing, as the golden records.

## Fix

Push the entry after the clear (and persist, if the flag is mirrored into it). Record a golden case first.

## Resolution (2026-12-04)

Closed by quick 261204-nnf (commits 1dfc9228c for the RED golden expectation, b5f7deb20 for the poll fix, f41c01eea
for the RED pins and 183186572 for the observe-op fix).

- Nothing to persist. The flag is not mirrored into the library entry: a grep of `src-tauri/crates` and `src/common`
  finds `forcedWindowsViaBottle` only on the `steam_metadata` side (`gamelib-steamlib`'s `metadata.rs` and
  `reconcile.rs`, gamelib-steamcm's metadata-cache round-trip struct `meta_entry.rs`, and the steampoll event
  name), never in an entry builder or a `GameInfo` type. The renderer reads it only through `getSteamBridgeRoute`.
  So the push is the entry as held: `rev`, the mirror and `steam_library` are unchanged.
- The fix. `clear_forced_windows` answers whether it wrote, and a new `push_held` re-pushes the entry the owner holds
  (nothing when it holds none). The poll sink's `ForcedWindowsViaBottleCleared` arm pushes after every clear that
  wrote, because a deferring tick sends the clear with no `uninstalled` event behind it. The
  `steamlib_uninstall_observe` op pushes only on its deferral return, because every other arm's uninstall edit
  already pushes the entry. `metadata.rs` is unchanged although this todo named it.
- The golden. The five `poll_events--*forcedWindowsViaBottleCleared*` recordings are untouched, as are the other
  recordings, `cases.json` and both MANIFESTs. The changed expectation is three named push deltas in
  `golden/poll_events/deltas.json` (`edge-09`, `-bridge-authoritative`, `-corpus`: the recorded clears of a `true`
  flag over a held entry), recorded and committed RED before the fix: the replay expects the recorded emits followed
  by one `pushGameToLibrary` of the recorded entry before the step, the same `rev` and persist count, and the
  recorded bytes. RED at HEAD: `poll_events--edge-09-forcedWindowsViaBottleCleared: step 0: emits` (left `[]`).
  `-flag-false`, `-no-metadata-entry` and all 11 write_sites uninstall recordings replay unchanged. The guard pins
  `deltas.json` to the four lists, disjoint.
- The pins. `a_deferred_observation_pushes_the_entry_after_the_forced_windows_clear` (bottle and bridge push the
  entry as held; a flag already false, or no entry, pushes nothing) was RED at
  `Bottle: a deferred observation pushes the entry as held after the clear` (left `[]`).
  `a_forced_windows_clear_for_an_app_the_library_does_not_hold_pushes_nothing` passes as written. Mutations: M1 (the
  sink's push dropped) failed the replay at `edge-09 ... step 0: emits`; M2 (push whatever the clear answered) failed
  it at `-flag-false: step 0: emits`; M3 (the deferral push deleted) failed the deferral pin; M4 (push after every
  clear in the observe op) failed the uninstall replay on `write_sites--poll-uninstall-forced-windows-cleared` and
  the deferral pin.
- No TS twin. `clearForcedWindowsViaBottle` (`gameSessionState.ts`) has no production caller, and no TS file changed.
- What remains. The game page's bridge-route row fetches once per `[runner, app_name]` (or on a tab switch, which
  remounts it), so a push does not refresh it while the tab is open. Filed as
  `2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md`.
