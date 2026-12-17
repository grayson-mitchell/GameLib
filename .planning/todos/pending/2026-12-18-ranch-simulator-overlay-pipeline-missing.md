---
created: 2026-12-18T00:00:00.000Z
title: "Ranch Simulator reports overlay_pipeline=missing"
area: steam
severity: minor
platform: macos
ready: live-gate
---

## Problem

Ranch Simulator (1119730) logged `format=90 (RGB10A2Unorm) overlay_pipeline=missing` while the other four gate titles read present; the overlay was not tried on it. `raiseWineGameWindow` also found no window after 12 attempts.

Seen in the phase 97.3 live gate: `.planning/phases/97.3-steam-bridge-cutover-ts-deletion-and-live-gate/97.3-UAT.md`, Notes and Close-out.
