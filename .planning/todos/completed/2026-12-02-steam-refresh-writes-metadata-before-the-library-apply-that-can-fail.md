---
created: 2026-12-02T06:55:00.000Z
title: "Steam Refresh: the steam_metadata updates are written before the library apply, so a failed apply leaves new metadata and an old library"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs (Run::apply_result)
  - src/backend/storeManagers/steam/library/rustRefresh.ts (applyRustRefreshResult: the TS original, same order)
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/refresh--apply-throws-sync-failed.json
severity: minor
platform: any
ready: code
---

## Problem

`apply_result` applies the `steam_metadata` entries first and the library through the owner second, copied from the
TypeScript (golden `refresh--apply-throws-sync-failed`). When the owner refuses the write the Refresh reports
`sync-failed` and the shim rethrows, but the metadata is already changed while the library is not.

## Why it is parked

The production owner's `apply_refresh` does not refuse (`OwnerPort` returns `Ok` for it), so the window needs a future
owner failure. A retry Refresh rewrites both, and the metadata entries are caches.

## If it ever matters

Apply the library first and the metadata after it, or roll the metadata back on a refused apply. The compare-and-set
`apply_metadata_updates` makes the second order safe.

## Resolution (2026-12-04)

Fixed in quick 261204-nnh, commit `492bc9084`.

`Run::apply_result` in `gamelib-steamsvc/src/refresh.rs` now applies the library through the owner first, then the
`steam_metadata` updates under the compare-and-set (`apply_metadata_updates`), then the after-refresh reconcile. The
`?` on the owner's reply returns before any metadata entry is written, so a refused apply leaves `steam_metadata` as it
was. The metadata write stays before the reconcile because the reconcile reads it: `Owner::is_bridge_authoritative`
looks up `metadata_entry` from inside the reconcile loop, and it must see this Refresh's entries. Of the two options
above, the library-first order was taken, not the rollback, because the compare-and-set already makes the second order
safe. The owner's `apply_refresh` reads no `steam_metadata`, so moving the write after it changes none of its inputs.

Where this todo was not exact. `rustRefresh.ts` was already deleted in 90-18 (`7fcd36862`) and nothing in `src/` or
`meta/` imports it, so there was no TypeScript side to keep in parity. The golden was not re-recorded or edited: the
difference is the one entry in the new `tests/fixtures/golden/refresh/deltas.json`
(`refresh--apply-throws-sync-failed`), and the replay derives the expectation by a rule, `refused_apply_metadata` (a
case whose recorded `steamlib_apply_refresh` carries a reject expects its seed metadata file). A guard test pins
`deltas.json` to exactly the cases that rule changes. `refresh--mac-apply-failure-not-a-fallback` did not change,
because its reply carries no metadata updates and it seeds no metadata file.

Evidence, all run on 2026-12-04. Step 0: the `gamelib-steamsvc` crate passed 171 and failed 0 (`golden_refresh` 7
passed), clippy (1.99.1, `--all-targets`) reported 0 warnings, and the retired `steamSvcRefresh.oracle.test.ts` passed
3 of 3. RED, with the tests and the delta in place and the old order: `golden_refresh` 7 passed, 2 failed. The replay
failed with `refresh--apply-throws-sync-failed step 0: the metadata file was {... "metacritic_score":70 ...}, expected
{... no metacritic_score ...}`, and the new order test
`a_refresh_writes_steam_metadata_after_the_library_apply_and_before_the_reconcile` failed with "the library apply runs
before the Refresh writes steam_metadata": at the `steamlib_apply_refresh` call app 10 already held
`metacritic_score: 88`. The guard test passed at RED. GREEN: `golden_refresh` 9 passed, 0 failed; the crate 173
passed, 0 failed; clippy 0 warnings; the retired oracle 3 of 3; `cargo fmt --check` clean.

The residual, accepted. If the process dies between the library write and the metadata write, the library is new and
the metadata cache is old until the next Refresh rewrites it. That is the reverse of the old window, and now it is the
cache, not the library, that lags.

The related todo `2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame` stays open. The same compare-and-set
runs against the same `sent` copy, so its window is unchanged by this order.

Owed, not run: no live check. The production owner's `apply_refresh` never refuses, so a running app cannot show the
window. The replay and the order test are the evidence.
