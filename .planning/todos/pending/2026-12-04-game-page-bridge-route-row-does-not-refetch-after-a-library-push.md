---
created: 2026-12-04T20:00:00.000Z
title: "The game page's bridge-route row does not refetch after a library push, so its route, reason and installedIn stay as first fetched"
area: ui
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/Game/GamePage/components/AppleWikiInfo.tsx
  - src/backend/storeManagers/steam/bridgeRouteVerdict.ts
found_by: 'quick 261204-nnf planning'
---

## Problem

The game page's bridge-route row (`AppleWikiInfo.tsx`) fetches `getSteamBridgeRoute` in an effect keyed on
`[gameInfo.runner, gameInfo.app_name]`, and only remounts when the user switches tabs (`TabPanel` renders the active
tab only). A `pushGameToLibrary` for the same app changes neither key: the forced-Windows clear's push (quick
261204-nnf) or an uninstall's. So while the tab is open the row's route, its reason (`user-forced-bottle`) and
`installedIn` stay as fetched, although the verdict reads the forced flag (`bridgeRouteVerdict.ts:71`) and the
install state, both of which an uninstall changes. The Rust push cannot reach this; it is a renderer change.

## Fix

Refetch when the pushed entry's install state changes, for example by adding `gameInfo.is_installed` and the install
platform to the effect's dependencies. Keep the cancel guard, and add a jest test that a push flipping `is_installed`
refetches the route.
