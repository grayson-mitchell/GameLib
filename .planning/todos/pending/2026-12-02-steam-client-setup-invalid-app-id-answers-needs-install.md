---
created: 2026-12-02T05:41:00.000Z
title: "Steam client setup: an invalid appId answers status needs-install, so a caller that branches on status opens the install flow for a bad id"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs (ClientSetup::ensure_steam_client_ready, the numeric guard)
  - src/backend/storeManagers/steam/clientSetup.ts (ensureSteamClientReady: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

A non-numeric appId answers `{status: 'needs-install', ready: false, error: 'Invalid appId: "..."'}`. The `error` is
the only thing that tells it apart from a real missing client. A caller that branches on `status` and ignores `error`
would raise the guided-install consent for a bad id. Nothing is emitted for it, so the renderer's own
`steamClientSetupRequired` listener is not fooled; the exposure is a native channel (90-15) or the install shim
(90-16) that reads `status` alone.

Recorded by the 90-06 oracle (`client_setup--non-numeric-appid`) and copied as recorded by 90-09 (D-18).

## If it ever matters

Add a distinct status (`invalid-app-id`) once every consumer is native, and change the golden in a separate,
recorded step. Until then the two callers must check `error` first.
