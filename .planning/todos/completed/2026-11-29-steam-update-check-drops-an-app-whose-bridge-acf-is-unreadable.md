---
created: 2026-11-29T18:00:00.000Z
title: "An update check that cannot read a bridge app's ACF drops the app instead of reporting it unknown"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/updateDetection.ts
  - src-tauri/crates/gamelib-steamlib/src/updates.rs
found_by: '89-06 recorded it (`updates--bridge-acf-unreadable-no-candidate`); 89-21 filed it.'
---

## Problem

`classify` documents that an unreadable bridge ACF "is reported as unknown by the caller", but the caller drops the app: no result, no cache entry, and a prior entry stays as it was with its old `checkedAt`.

## Copied, not fixed (D-20)

The owner receives no observation for the app (the TS sends none), so the cache is unchanged, as the golden records.

## Fix

Send an `unknown` observation for the app, or drop the claim from the comment. Record a golden case first.

## Resolution (2026-12-03)

Fixed in quick 261203-qaq (RED `29e5acacb`, fix `125d0004a`). The app is now sent, not dropped. `candidate` on
`steamlib_update_needs_pics` and `steamlib_update_observe` is nullable (zod `steamlibObservation`, the regenerated
`SteamlibUpdate*Args` in `ipc_contract.rs`, and the crate's `UpdateObserveArgs`, where the key stays required). `null` means a
bridge bottle holds the app and its ACF did not read. `classify` keeps such an app as a candidate, the pass asks no PICS for
it, and it is observed with `candidate: null` and `pics: notAsked` in library order. The owner decides `unknown` with reason
`acf-unreadable`, the installed build and branch of its prior state (else `""` and `public`), no target, pending or
estimate, `checkedAt` the pass clock, and clears the app's PICS time. The comment in `classify` now says what happens.

Where the todo was not exact: "Record a golden case first". The case already existed (`updates--bridge-acf-unreadable-no-
candidate`, recorded in 89-06), and the oracle was deleted in 89-19, so nothing could be recorded. It is a named delta in
`golden/updates/deltas.json`: the replay derives the unreadable observation from the recorded
`steampoll_acf_read_update_from_dir` call that answered null (rule U) and expects one result and cache entry for app 2001
with no PICS time. A native read that answers nothing (`updates--acf-read-unavailable-no-candidate`) still sends nothing.

Evidence. Before the fix: the two new `updateDetection.test.ts` cases failed (no observation for 101). After: the four jest
suites (updateDetection, its exit test, updateShims, rustInvokeSchemas) passed, 293 tests (291 before); `pnpm codecheck` and
`pnpm check:ipc-contract` exit 0; `cargo test --bin gamelib-shell steamlib_dispatch` 7 passed; the crate's `dispatch` tests
20 passed (19 before); `golden updates: decisions replayed 65` (64 before); the whole crate passed, 166 tests, 0 failed.

Owed, not run: a live update pass on any OS with a bridge app whose ACF cannot be read, and the badge it then shows.
