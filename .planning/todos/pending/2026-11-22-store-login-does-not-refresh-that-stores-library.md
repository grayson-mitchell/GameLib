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
