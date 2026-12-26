---
created: 2026-12-07T00:00:00.000Z
title: "After one Steam-key Activate, GameLib's library needs a manual Refresh before the newly owned game appears"
area: humble
files:
  - src/frontend/screens/Humble/Keys/components/HumbleClaimWizard/index.tsx
  - the redeem-steam-key refresh origin (grep `redeem-steam-key`)
severity: medium
platform: macos
ready: blocked
---

## PARKED 2026-12-24: waits for a Humble game to test with

Operator decision: the fix has landed (see "Landed" below) and only its live check is left. That check uses up an
unrevealed Humble Steam key for a game the account does not own yet, and none is available now. Unpark (set `ready:`
back to `live-gate`) when one is.

## Problem

Found in the 94-32 live gate (item 2). After the one-click Activate the modal reported success and the game showed in
Steam, but GameLib's own library did not show it until the operator pressed Refresh. The log shows the redeem path does
start `refreshLibrary runner=steam origin=redeem-steam-key` and a mac-owned read (`mac-owned ok subscribed=1140
games=398`) right after the redeem, so the refresh ran before Steam's own library had picked the new app up, or the
result was not applied to the visible library.

## Wanted

A single explicit activation makes the game appear without a manual Refresh (a short retry of the owned-apps read, or
re-reading once Steam reports the new app). Find out which of the two it is first.

## Landed (2026-12-24), waits for its live check

The log shows the Mac refresh ran and applied cleanly (`mac-owned ok`, `finish_ok`), so the apply path is not the
cause; the Mac read comes from the running Steam client, which lags the redeem. `refreshLibraryAfterRedeem`
(`src/frontend/helpers/refreshAfterRedeem.ts`) now refreshes once (awaited), then retries in the background at 3 s, 6 s
and 10 s until the Steam library grows. Both redeem call sites use it. Live check: one Activate on an unrevealed Humble
key must show the game without a manual Refresh.
