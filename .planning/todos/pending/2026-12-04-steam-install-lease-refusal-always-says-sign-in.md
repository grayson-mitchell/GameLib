---
created: 2026-12-04T12:00:00.000Z
title: "Steam native install tells the user to sign in for every lease refusal, including shutting-down and client-not-ready"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/install.rs (result_for_refusal)
  - src/backend/storeManagers/steam/gameInstallDepot.ts (installResultForRefusal, until 90.1-27)
severity: medium
platform: any
ready: code
---

## Problem

When the `user-install` lease is refused, the native install fails with the not-signed-in copy whatever the refusal
word was. That includes `shutting-down` (GameLib is quitting) and `client-not-ready` (the CM is down), so a signed-in
user is told to sign in and offered the Sign in affordance for a failure that signing in cannot fix.

The TypeScript `installResultForRefusal` did the same: all six recorded cases (`install_flow--lease-refused-*`,
recorded by the 90.1-05 oracle) answer `gamelib:steam.download.error.notSignedIn`. 90.1-15 copied it as recorded
(D-18).

## Fix

Map the refusal word to its own copy: keep not-signed-in for `not-signed-in`, `token-absent`, `token-unreadable` and
`logon-rejected`; give `shutting-down` no dialog (or a quiet abort) and `client-not-ready` the connection-dropped copy
with Retry. Re-record the two affected goldens with the new answers.
