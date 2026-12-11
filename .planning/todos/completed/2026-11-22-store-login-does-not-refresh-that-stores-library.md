---
created: 2026-11-22T12:00:00.000Z
title: Signing in to a store does not refresh that store's library, so its games stay missing and its filter stays greyed out
area: library
severity: minor
platform: any
ready: code
---

## Problem

Seen during Phase 100 UAT (test 7, 2026-11-22). The operator had no Epic games listed and the Epic store filter was
greyed out. To test an Epic game they signed in to Epic, but the library did not pick up the Epic games on its own
after sign-in.

## Expected

Completing a sign-in to a store (Epic, GOG, Amazon, Steam) refreshes that store's library straight away, so its games
appear and its filter enables without a manual Refresh.

## Notes

Not a Phase 100 defect: the game page is unaffected. Start by checking what the login flow's success path calls for
the newly signed-in store, and whether the store filter's enabled state re-derives when that library lands.

## Resolution

Diagnosed and fixed by `.planning/debug/store-login-no-library-refresh.md` (2026-12-12). The sign-in did call a
scoped refresh for every store; the games stayed missing for three reasons that all trace to the store pushes having no
order against the RPC replies (85-17, Pitfall 8):

1. The library array was committed from a stale snapshot. Fixed earlier the same evening as the sign-in (`c4dc3df273`,
   store followers), about two and a half hours after the UAT sign-in, and never re-checked against a sign-in.
2. The account name set by the sign-in was written back to empty by the identity re-read at login, and nothing re-read it
   when the identity push landed, so the store's games and filter row stayed hidden. Fixed by the sign-in identity
   follower (`registerSignInIdentityFollower`).
3. A sign-in that finished while any refresh was running had its refresh dropped. Fixed by `rerunIfBusy`.

The Store filter needed no change: its row and count derive from the account name and the library array.
Regression suite: `src/frontend/state/__tests__/storeLoginRefresh.test.ts`.
