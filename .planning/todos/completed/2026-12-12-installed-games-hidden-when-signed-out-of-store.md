---
created: 2026-12-12T12:00:00.000Z
title: Installed games of a store you are signed out of disappear, and that store cannot be picked in the Store filter
area: library
severity: medium
platform: any
ready: code
---

## Problem

Seen by the operator on 2026-12-12 while live-verifying the store sign-in fix (debug session
store-login-no-library-refresh, commit 1118e64e9e). Signing out of Epic removed every Epic game from
the library, installed ones included; GOG behaves the same. Steam already does the right thing:
installed Steam games stay visible while signed out, and Steam can still be selected in the Store
filter.

## Expected

For every store (Epic, GOG, Amazon, Steam), installed games stay visible after sign-out, and the
store stays selectable in the Store filter whenever it has at least one game to show, signed in or
not. Only owned-but-not-installed games depend on being signed in.

## Notes

- `src/frontend/screens/Library/index.tsx` `connectedStores` (~line 344) gates GOG/Epic/Amazon on
  `username`/`user_id` only; Steam goes through `steamVisibility.storeConnected` from
  `steamLibraryVisibility.ts` (`resolveSteamVisibility` / `selectVisibleSteamLibrary`), which is the
  model to generalise. `makeLibrary` applies the matching gate and the two are pinned together by
  `connectedStoresParity.test.ts` (threat T-34.11-12: no store row over zero games), so change both
  sites together and keep the parity and the "no permanent-0 row" invariant.
- The prune-on-disconnect logic below `connectedStores` (`pruneDisconnectedStores`, 260926-gs1)
  clears a store selection when the store disconnects; it will need to key on "store has games to
  show", not "signed in".
- Check the data side too: sign-out may also empty the store's library array (logout path /
  `resetRunnerLibrary` in `authState.ts`), in which case installed entries must be kept or rebuilt
  from the installed records, as the Steam path does.
