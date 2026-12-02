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
