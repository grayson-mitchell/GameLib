---
created: 2026-12-04T15:30:00.000Z
title: "Steam registered update with no readable ACF and no known state still hands off to Steam and polls from build ''"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/update_native.rs (update_registered_game)
severity: minor
platform: any
ready: code
---

## Problem

`update_registered_game` reads the native ACF and the owner's cached update state. When the ACF cannot be read and
the owner holds no state, nothing says the game is installed at all, yet the update is still handed to Steam: the
`steam://nav/games/details/<appId>` link opens and the update-aware poll starts with `awaitingUpdate: { fromBuild: '' }`
and no target build. The poll then waits for an update that may not exist, and the queue reports the hand-off as owned.

The TypeScript `updateRegisteredSteamGame` did the same (`update_native--no-acf-hands-off`, recorded by the 90.1-07
oracle). 90.1-17 copied it (D-18).

## Fix

With no ACF and no known state, answer `{ status: 'error', error }` naming the missing manifest (or route to the
install path) instead of opening the details page and starting a poll. Re-record the golden case and pin the new
answer in `golden_update_native.rs`.
