---
created: 2026-12-02T05:50:00.000Z
title: "Steam Refresh metadata apply: a TS mirror write queued for the Rust store host but not yet applied is invisible to the compare"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/refresh_inputs.rs (apply_metadata_updates)
  - src-tauri/crates/gamelib-store/src/host.rs (Store::set_if_unchanged)
  - src/backend/storeManagers/steam/library/rustRefresh.ts (applyRustRefreshResult: the TS original, under withPlatformCaptureLock)
severity: minor
platform: any
ready: code
---

## Problem

`apply_metadata_updates` skips a `steam_metadata` entry that a concurrent writer changed while the Refresh ran,
by comparing the store's current value with the copy taken before the call, atomically (`Store::set_if_unchanged`,
P-05). That replaces the TS `withPlatformCaptureLock` section plus `isDeepStrictEqual`.

The compare sees the Rust store host's state. A TypeScript `steamMetadataStore.set` reaches the host as a mirror
frame (the sidecar's frame worker, 85-17). A frame the sidecar has sent but the host has not yet applied is not in
the host's view, so for that window the compare reads the older value, finds it equal to what was sent, and writes the
Refresh's entry over the TS write. The TS write is then applied after it, so the host ends on the TS value, but the
Refresh's fields are lost for that entry until the next Refresh, and the rev order the renderer sees is
Refresh-then-TS. It is the same class as the Phase 89 apply-versus-queued-frame window.

## Why it is parked

The window is the frame's flight time (milliseconds), against a Refresh that is minutes apart. The old TS lock did
not close it either for a write made by a different process. A TS write that lands during the Refresh's up to 150 s
network wait, which is the case T-79-127 was written for, is covered.

## If it ever matters

Order the apply behind the host's queue: run it on the host's dispatcher through `StoreHost::post` (which runs after
every change already queued), or have the sidecar flush its mirror frames before the apply begins, so the host's view
is current when the compare reads it.

## Resolution (quick 261205-3bv, 2026-12-05)

**Decision.** A bounded fence on the shell's store-frames FIFO. `Dispatcher::wait_received`
(`src-tauri/src/store_dispatch.rs:683`) waits until the worker has finished every frame the shell had received when
the call began; frames received later do not extend it. `Dispatcher::new` registers it on the host as a
`QueuedWritesFence` (`gamelib-store/src/host.rs:758`, `StoreHost::set_queued_writes_fence` at :812) through a
`Weak`, so host and dispatcher form no cycle. `Store::wait_queued_writes` (host.rs:355) asks it, reading one
host-wide slot at call time, so the fence reaches `steam_metadata` even though `install_steamsvc` opens that store
before `store_dispatch::configure` builds the dispatcher. `apply_metadata_updates` calls it once, before its first
compare (`gamelib-steamsvc/src/refresh_inputs.rs:534`), with `QUEUED_WRITES_MAX` = 2 s. A host with no fence answers
at once, so every steamsvc golden replays unchanged.

**Why `StoreHost::post` closes nothing.** `post` orders work behind the host's event channel. `apply_locked` sends a
change to that channel only after the view is updated, under the store's lock (host.rs:466), so every change in it
is already visible to `set_if_unchanged`. The unapplied frame is not there: it sits in `store_dispatch`'s
`Queue.items`, or it is still in the sidecar's stdout pipe. Running the apply on the `store-events` thread would also
stall event delivery for every store while it ran.

**Why the sidecar flush was not taken.** The apply runs inside the one `steamsvc_refresh` invoke, after a CM wait of
up to 150 s, so a flush the shim ran before invoking would not be "before the apply". The full version is a
Rust-to-sidecar round trip that calls `MirrorRegistry.flushStores`. A write the sidecar makes after it handles that
barrier still races, over a longer interval (three more pipe crossings plus the drain), so it moves the residual
rather than removing it, and it adds a sidecar channel Phase 99 must delete.

**The residual.** A frame still in the sidecar's stdout pipe when the apply begins has no causal order with the
apply. It linearizes after it, exactly as a TypeScript write made a moment later does, and the host still ends on the
TypeScript value. No barrier removes that cross-process concurrency.

**Bound and the Rust shutdown contract.** The wait runs inside the Refresh's existing `steam-refresh` registrant,
holds none of its own, spawns no thread, task or process, and its 2 s bound fits the 3.5 s exit drain budget. It is
never taken on the worker's own thread (`wait_received` answers false at once on `store-frames`), and the apply
holds no store lock while it waits. At the deadline (the worker paused for a safety removal, or never started) the
apply logs one fixed-words line with no app id and goes ahead under the compare-and-set, as before.

**Tests.** The regression test is
`store_dispatch::tests::store_frame_a_refresh_metadata_apply_waits_for_a_received_frame_before_its_compare`, on the
real `Dispatcher`: the worker is paused, a TypeScript `set` frame is received, and the apply must block in the fence.
With the plumbing in place but no call in the apply it failed:

    the metadata apply compared while a received frame was still queued: MetadataApply { applied: 1, stale: 0, refused: 0 }

With the call it passes at `(applied, stale, refused) == (0, 1, 0)`, the store holds the TypeScript value, no
`__timestamp.10` is written, and the only event is the frame's `applied` ack. Counts: `store_dispatch::` 25 -> 28,
gamelib-store `set_if_unchanged` 10 -> 14 (crate 173 -> 177), gamelib-steamsvc 173 -> 175 (`refresh_inputs` 15 -> 17),
`golden_refresh` 9 unchanged.
