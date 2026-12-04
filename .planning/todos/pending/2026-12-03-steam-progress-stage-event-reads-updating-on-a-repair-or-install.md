---
created: 2026-12-03T09:50:00.000Z
title: "Steam depot progress: a stage event sends status updating with a delta context even on a repair or plain install"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/progress.rs (ProgressMapper::on_event, the Stage arm)
  - src/backend/storeManagers/steam/depotRust/progressBridge.ts (createProgressBridge: the TS original)
severity: minor
platform: any
ready: code
---

## Problem

The `stage` branch always sends `gameStatusUpdate` with status `updating` and the planning or committing context. It
does not look at the bridge's `opts`. A repair bridge (`repair: true`) or a plain install that got a `stage` event
would flip the card from `repairing` or `installing` to `updating`. Only delta (update) jobs emit `stage` today, so
nothing live hits this; it is a latent trap for the first non-delta job that reports a stage.

Recorded by the 90.1-06 oracle (`progress--repair-wins-over-update`, `progress--install-sequence`) and copied as
recorded by 90.1-11 (D-18).

## If it ever matters

Send `repairing` on a repair bridge (and skip the delta context on a non-update bridge), then change the two goldens
in a separate, recorded step.
