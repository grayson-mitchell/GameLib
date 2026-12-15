---
created: 2026-12-06T00:00:00.000Z
title: "The Epic store tab offers a 625 MiB EOS overlay install on macOS, where the overlay cannot draw"
area: settings
files:
  - src/frontend/screens/Settings/sections/StoreSettings/index.tsx:88 (`<EosOverlay />` rendered on every platform)
  - src/frontend/screens/Settings/sections/StoreSettings/EosOverlay.tsx (install / update / remove panel)
  - src/frontend/screens/Settings/sections/GamesSettings/index.tsx:313 (per-game switch, already Linux-only)
  - .planning/spikes/096-eos-overlay-crossover-render/README.md
  - .planning/spikes/097-eos-overlay-renderer-flag-patch/README.md
severity: minor
platform: macos
ready: code
completed: 2026-12-11
resolved_by: aa407a1cae
---

## Problem

On macOS the Epic tab of Store Settings offers to install and update the Epic Online Services
overlay: a 247 MiB download, 625 MiB on disk. Nothing on macOS can use it. Spikes 096 and 097
showed that the overlay's renderer (CEF 128) crashes about 12 s after start under CrossOver on
D3DMetal, DXVK and wined3d. Patching it to software drawing, and Obelisk's font fix, leave the
crash unchanged. The per-game switch is already Linux-only, so a Mac user can download the
overlay but never enable it.

## Solution

Hide the EOS overlay panel on darwin (`platform === 'darwin'` in `StoreSettings/index.tsx`, as
`GamesSettings` does for the per-game switch). Alternatively, render it declined with one neutral
line saying the overlay does not run under CrossOver. If a Mac already has it installed, keep the
Remove action reachable so the 625 MiB can be reclaimed. Update the StoreSettings tests that
assert the panel renders. Re-test with spike 096's `run.sh` if a CrossOver or overlay release
changes the picture.

## Resolution

Done in 91.2-27 (`aa407a1cae`, D-45): the Epic tab no longer renders `<EosOverlay />` when the platform is `darwin`
(Linux, Windows and a not-yet-loaded platform keep it). The panel was hidden outright, so a Mac that already holds the
overlay has no Remove action in the UI; the overlay is deferred on macOS (D-07), and live gate item 4 (v0.15.5)
installed and removed it before this change.
