---
created: 2026-11-29T18:00:00.000Z
title: "A native in-flight push that is rejected last leaves Rust holding the app in flight"
area: steam-library
severity: medium
platform: any
ready: code
files:
  - src/backend/storeManagers/steam/gameSessionState.ts
  - src-tauri/crates/gamelib-steamlib/src/session.rs
found_by: '89-06 recorded it (`session--native-push-rejected-last-leaves-rust-in-flight`); 89-21 filed it.'
---

## Problem

`TokenedInFlightMap` sends `steamlib_session_native` fire and forget and logs a rejected call once. When the `End` that clears an app is the one rejected, Rust keeps the app in flight (and the install poll's native-in-flight arm) until the next push for that app, while the TS table says it is not.

## Copied, not fixed (D-20)

The three max registers make delivery order irrelevant (D-26), but a message that never arrives is still lost, as the golden records.

## Fix

Retry an `End` once on rejection, or have the owner time a flag out when the run's token has no poll behind it. Record a golden case first.
