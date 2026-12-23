---
created: 2026-12-18T00:00:00.000Z
title: "GameLib counts Steam as signed in when there is no stored refresh token"
area: steam
severity: medium
platform: macos
ready: code
---

## Problem

Log: `logged in but no stored refresh token - cannot reconnect`. The update confirm then says to sign in to see the update size, while the rest of the app shows Steam as signed in.

Seen in the phase 97.3 live gate: `.planning/phases/97.3-steam-bridge-cutover-ts-deletion-and-live-gate/97.3-UAT.md`, Notes and Close-out.

## Resolution (2026-12-24): not a defect, no code change

GameLib did not count Steam as signed in. The finding was inferred from the log line `logged in but no stored refresh token`,
where "logged in" is only the persisted `isLoggedIn` key.

- The log of that run (`~/Library/Logs/GameLib/gate-97.3/stop-after.gamelib.log`, booted 22:24:33) reads
  `sign-in outcomes: ... steam:expired` at 22:24:36, before the update confirm at 22:50:28.
- An `expired` outcome sets `credentialsMissing`. The Manage Accounts tile then reads "Sign-in expired" with Reconnect, and the
  Library shows a sign-in row. The update confirm's "Sign in to Steam to see the size of this update." agrees with both.
- 98.5-UAT item 52 ran this scenario live and passed: with the dev vault moved aside, `credentialsMissing` was set and the
  operator saw the expired banner with Reconnect; signing in again cleared it.

The run used the dev secret vault, a file in `$TMPDIR`. Steam read `healthy` from it at 05:38 and `expired` at 21:51 the same day,
so the token left the vault in between. What removed it was not found. A packaged build uses the Keychain, not this file.

Re-run on 2026-12-24: the `gamelib-steamsvc` and `gamelib-signin` tests and the frontend and common sign-in tests all pass.

Not checked: what the tile showed on the night itself; the UAT did not record it.
