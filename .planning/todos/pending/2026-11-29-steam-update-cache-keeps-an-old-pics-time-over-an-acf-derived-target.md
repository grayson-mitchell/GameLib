---
created: 2026-11-29T14:40:00.000Z
title: "The update cache keeps an old PICS time beside a target that came from the ACF, and reuses it as a PICS answer"
area: steam-library
severity: minor
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/updateDetection.ts
  - src-tauri/crates/gamelib-steamlib/src/updates.rs
---

## Problem

`detectSteamUpdates` stores a Steam-registered app whose ACF says an update is pending with `targetBuild` read from the ACF
(`TargetBuildID`) and calls `cache.set(next, picsAt)` with `picsAt` undefined. `set` leaves any earlier PICS time in place. The
cache therefore holds a target that PICS never said, next to the time of a PICS answer that may have said something else.

On the next pass, if the ACF no longer shows a pending update and Steam is not running, the reuse test
(`cached.targetBuild && same branch and kind && now - picsAt < STEAM_UPDATE_PICS_TTL_MS`) passes on that pairing and the
ACF-derived target is reused as if PICS had returned it, for up to ten minutes from the older answer.

Found while porting the decision to `decide` (89-10). The effect is bounded (a badge built from the ACF target rather than a
fresh PICS read, inside the TTL) and no golden case records it, because the goldens never run a pending pass between two PICS
answers for one app.

## Copied, not fixed (D-20)

`decide` returns `pics_at: None` for the pending branch and `UpdateCache::set` leaves the recorded time, exactly as the TS does.

## Fix

Clear the app's PICS time when a pending-ACF decision is stored (or store the target's source beside it), then add a golden
case that runs pending between two PICS answers.
