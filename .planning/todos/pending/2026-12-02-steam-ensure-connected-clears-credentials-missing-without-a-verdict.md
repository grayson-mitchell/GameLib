---
created: 2026-12-02T05:10:00.000Z
title: "Steam session: an open session deletes credentialsMissing directly, so a stale sign-in row can outlive the repair"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/session.rs (SessionPolicy::ensure_connected)
  - src/backend/storeManagers/steam/rustSession.ts (ensureConnected: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

`SessionPolicy::ensure_connected` deletes `credentialsMissing` through `ConfigPort` when the CM session is already
open, again without a verdict or a publish. A "sign in" row that was showing because of the flag can stay on screen
until the next publish.

Recorded by the 90-04 oracle (`session--ensure-connected-open`) and copied as recorded by 90-08 (D-18).

## If it ever matters

Send `Verdict(Healthy)` under the epoch fence and let the owner clear the flag and publish.
