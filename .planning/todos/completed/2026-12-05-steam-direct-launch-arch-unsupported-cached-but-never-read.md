---
created: 2026-12-05T12:00:00.000Z
title: "Steam direct-launch verdict caches mac-arch-unsupported but never reads it back"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs (the v4 cache read and write)
severity: minor
platform: any
ready: code
status: "DROPPED 2026-12-06. Accepted quirk: the v4 cache write for an arch-unsupported verdict is dead but harmless; the verdict is recomputed each launch. Revisit only if that recompute shows up as a cost."
---

## Problem

The verdict is written to the v4 cache, but the cache read honours only a cached `steam-drm`, so it is recomputed every time and the write is dead. The Rust keeps it (D-18).

Source: 90.2-03 quirk 8 (kept by 90.2-12); cases `dl--i386-only-arch-unsupported`, `dl--arm64-only-on-intel-arch-unsupported`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Either honour a cached arch verdict keyed on the buildid, or stop writing it; re-record the two cases.
