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

## Diagnosis (2026-12-30, quick 261230-i41)

- `overlay_pipeline=missing` is expected. Steam's overlay has no RGB10A2 pipeline, and the shim builds one at the first
  overlay draw. Manor Lords logged the same line in spike 064 and its overlay drew correctly. How to read the line is now
  in `native/steam-bridge/overlay-shim/PINS.md`.
- The raise miss was a real bug, fixed in `1367507c91`. All 12 attempts aimed at the Unreal stub `Ranch_Simulator.exe` (pid
  48396); the window belongs to its child `Ranch_Simulator-Win64-Shipping.exe` (48427), which started a second later.
  Each retry now uses the processes of the monitor's latest poll.

## Owed: one live Play of Ranch Simulator

1. The game window comes to the front, and the log has `raiseWineGameWindow [bridge:1119730]: raised (...)`.
2. Shift+Tab shows an undistorted overlay, and the log has `variant_for: built RGB10A2Unorm pipeline`.

## Closed (2026-12-30): live check passed

- Raise: `raiseWineGameWindow [bridge:1119730]: raised (Ranch_Simulator-Win64-Shipping.exe pid=2126)` at 13:41:49.
- Overlay: passed by the operator's eye. The log cannot confirm it. Its `variant_for` line is absent because the launch log
  forwards only the first 50 shim lines (`SHIM_LINES_MAX`), and that cap was reached at 13:41:49.
