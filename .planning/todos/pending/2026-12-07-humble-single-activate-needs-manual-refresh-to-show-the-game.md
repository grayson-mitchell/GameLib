---
created: 2026-12-07T00:00:00.000Z
title: "After one Steam-key Activate, GameLib's library needs a manual Refresh before the newly owned game appears"
area: humble
files:
  - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
  - the redeem-steam-key refresh origin (grep `redeem-steam-key`)
severity: medium
platform: macos
ready: live-gate
---

## Problem

Found in the 94-32 live gate (item 2). After the one-click Activate the modal reported success and the game showed in
Steam, but GameLib's own library did not show it until the operator pressed Refresh. The log shows the redeem path does
start `refreshLibrary runner=steam origin=redeem-steam-key` and a mac-owned read (`mac-owned ok subscribed=1140
games=398`) right after the redeem, so the refresh ran before Steam's own library had picked the new app up, or the
result was not applied to the visible library.

## Wanted

A single explicit activation makes the game appear without a manual Refresh (a short retry of the owned-apps read, or
re-reading once Steam reports the new app). Find out which of the two it is first.

