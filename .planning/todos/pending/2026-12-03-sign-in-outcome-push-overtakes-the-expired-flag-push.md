---
created: 2026-12-03T09:00:00.000Z
title: "Sign-in rows: the outcome push can reach the renderer before the expired flag it goes with, and nothing redraws them when the flag lands"
area: ui
files:
  - src/backend/storeManagers/steam/session/signInFrames.ts (the verdict arm: applySignInVerdict, then record and publish)
  - src-tauri/src/sidecar.rs (the stdout reader: the frontendMessage arm relays at once, the store-frame arm only enqueues)
  - src-tauri/src/store_dispatch.rs (the store-frames worker: persist, then announce)
  - src-tauri/src/store_native.rs (install_renderer_push)
  - src/frontend/helpers/signInInputs.ts (collectSignInInputs, and its module doc)
  - src/frontend/state/authState.ts (applySignInProbeOutcomes)
  - src/frontend/screens/Library/index.tsx (the Steam sync notice reads the flag straight from the store)
  - src/frontend/screens/Library/librarySyncIndicator.ts
  - src/frontend/state/libraryState.ts (registerLibraryStoreFollowers)
  - src-tauri/src/engine_dispatch.rs (AFTER_STORE_CHANGES)
severity: medium
platform: any
ready: code
---

## Problem

Found while reading the code for quick 261203-chw (the Steam session policy now sends every sign-in verdict to the
sign-in probe owner, which sets the flag and publishes). This was read from the code and not seen in the running app.

When the owner (`applySignInVerdict` in the sidecar, until Phase 94) latches or clears an expiry flag, it writes the
flag and then publishes the outcome map straight after (`signInFrames.ts`: `applySignInVerdict`, then `record` and
`publish`). The two travel to the shell on the sidecar's stdout in that order, but they take different routes there:

- The outcome map is a `frontendMessage` frame. The reader arm in `sidecar.rs` re-emits it to the renderer at once.
- The flag is a store frame. The reader arm only queues it for the `store-frames` worker (`store_dispatch.rs`), which
  persists the file with a `sync_all` and only then announces the change, so `install_renderer_push`
  (`store_native.rs`) pushes it to the renderer after that (85-17).

So the outcome push normally reaches the renderer first, and the renderer's copy of the flag lags it.

The surfaces that read the flag redraw on the outcome map and read the flag from the renderer's store copy at that
moment: `collectSignInInputs` (the Library sign-in row, the Login tiles, the Steam install dialog) is called from
`authState.applySignInProbeOutcomes` and from the screens. With the flag still old they resolve the old state:

- an `expired` outcome with no flag yet reads as `unknown` (`resolveSignInState`: the flag is branch 1, a probe outcome
  is not), so the row shows nothing;
- a `healthy` outcome while the flag is still set keeps the "expired" row.

Nothing redraws them when the flag lands afterwards. Only the library arrays follow their stores
(`registerLibraryStoreFollowers` follows the Epic, GOG and Amazon library stores, and says Steam is not followed). The
row may therefore wait for the next redraw of the Library, for example the end of a Refresh.

This is true today for every verdict of Epic, GOG, Amazon and Steam. Humble's flag travels in its own push (it comes in
on `source` from `GlobalState`), so it is not affected. The module doc of `signInInputs.ts` still says the sidecar
writes the flags BEFORE it publishes the outcome push, so a re-render after the push reads the freshly written flag;
that holds on the sidecar's side and not at the renderer since 85-17.

The Library's "Steam sync failed" notice has the same gap: `resolveSteamSyncIndicator` hides a failed sync when
`steamCredentialsMissing` is set, and `Library/index.tsx` reads that flag from `steamConfigStore` on each render, so for
a moment after an expired verdict the general notice can show beside the sign-in row. It can already do that today for
a refused credential.

## Ways to fix it

Both have a pattern in the code already.

1. Follow the four flags in the renderer, as `registerLibraryStoreFollowers` follows the library stores: subscribe to
   the Epic, GOG, Amazon and Steam config stores for their expiry key and re-run `rearmFromCurrentState` (or the
   redraw the outcome push causes) when the value changes.
2. Queue the outcome push behind the store changes, as `AFTER_STORE_CHANGES` in `engine_dispatch.rs` does for
   `wineVersionsUpdated`, so the renderer has the flag before it hears the outcome. That list is for the engine's
   emitter, so the sidecar's relay would need the same ordering.

Whichever is chosen, correct the module doc of `signInInputs.ts`.

## Owed

A run in the app: let a Steam credential expire (or empty its Keychain slot on a signed-in account) and watch whether
the Library sign-in row appears at once or only after the next redraw.
