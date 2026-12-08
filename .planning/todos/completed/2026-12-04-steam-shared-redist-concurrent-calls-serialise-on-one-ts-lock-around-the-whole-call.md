---
created: 2026-12-03T16:18:47.000Z
title: "Steam shared-redist calls serialise on one TS lock around the whole call, not per depot then index"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/redist.rs (download_shared_redist_with)
  - src/backend/storeManagers/steam/bridge/sharedRedistLocks.ts (moved unchanged in 90.1-23)
severity: minor
platform: any
ready: code
---

## Problem

The TypeScript `downloadSharedRedistDepots` took two in-process FIFO locks: one per depot key (`depot:<cache>|<id>`)
around a depot's installscript-then-full-download section, and one per cache (`index:<cache>`) around each index
read-modify-write. Two launches that shared a cache waited only for the depot they both touched, and the manifest
summaries ran before the lock, so they could overlap.

The Rust `redist::download_shared_redist` (90.1-18) takes no cross-call lock, by decision D-09: until Phase 95 the
cross-call serialisation stays in TS, as one lock held around the whole call. That is coarser. A second launch now
waits for the first launch's every depot, its appinfo reads and its manifest summaries, not just for the depot both
need.

The golden `redist--concurrent-same-cache-fifo` (recorded by 90.1-08) is replayed as two sequential calls. That is
the order the per-depot lock produced for every `depot_job_run`, but not for the interleaved CM reads and manifest
summaries.

## Fix

When Phase 95 moves the bridge runner to Rust, give `redist.rs` its own per-depot and index lock (an in-process map of
key -> FIFO mutex, the depot lock taken before the index lock, never the reverse) and drop the TS whole-call lock.
Then replay the concurrent golden as two threads, asserting the recorded FIFO order of `depot_job_run`.

## Resolution

Closed by 95.1-04 (2026-12-09). The lock moved into Rust as `gamelib_steaminstall::redist_locks`: a per-key FIFO
ticket lock, `depot:<cache>|<id>` around each depot's section after its installscript names and `index:<cache>`
around every index read-modify-write. The depot lock may take the index lock; the reverse order is refused with a
typed error, so the two cannot deadlock. The concurrent golden `redist--concurrent-same-cache-fifo` now replays on two
threads and asserts the recorded `depot_job_run` order (call 1's `select_files` and `install`, then call 2's
`verify_only`) and that call 2's first locked job starts only after call 1's last one ends. The TS lock around the
whole call is retired with the TS runner in 95.1.
