---
created: 2026-12-07T00:00:00.000Z
title: "The Steam-key activation modal says 'this will only take a moment' with no progress indicator (the reveal alone took 11 s)"
area: humble
files:
  - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx (the activation modal)
severity: minor
platform: any
ready: code
---

## Problem

Found in the 94-32 live gate (item 2). The activation modal shows "this will only take a moment" and nothing moves.
The reveal step alone measured `durationMs=11182` (action-id discovery over 33 chunk fetches, the hidden window's page
load, then one post), before the Steam redeem. A static modal that long reads as hung.

## Wanted

A spinner (or an indeterminate progress bar) in the modal while the reveal and the redeem run, matching how the Keys
screen's Refresh button shows a spinner.

