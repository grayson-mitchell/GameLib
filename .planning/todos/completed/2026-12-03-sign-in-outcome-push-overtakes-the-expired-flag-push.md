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

## Resolution (2026-12-03)

Fixed in quick 261203-qar. The RED test is `30060fc53`, the follower fix `3b3ff3119`, and the Library fix `367fd599d`
(its gate and RED proof are in the same commit).

Fix 1 was chosen. The renderer now follows the four flags (`legendaryConfigStore.expired`, `gogConfigStore.expired`,
`nileConfigStore.expired`, `steamConfigStore.credentialsMissing`), as `registerLibraryStoreFollowers` follows the library
stores. Fix 2 was not used: the follower works whatever order the frames arrive in, and it also covers a flag that changes
with no outcome push at all (a credential latched during a Refresh, or an `invalidated` re-fetch); fix 2 would change the
Rust stdout reader for one frame kind, and the sign-in probe owner leaves the sidecar in Phase 94.

- The watcher is `followSignInExpiryFlags` in `signInInputs.ts`, so that module stays the only renderer code that names the
  four keys. It compares the four values as booleans with the last ones seen and calls back only when one differs, so
  other writes to the same stores (tokens, `userData`) and a repeated value do nothing.
- When a flag changes, the auth store re-publishes the outcome map as a fresh object with the same entries
  (`applySignInFlagChange`) and then re-arms. Every surface already redraws on that map and reads the flags at render, so
  the Library sign-in row, the Login tiles, the Steam install dialog and the store WebView needed no change, and a flag
  that lands re-arms a dismissed notice as the outcome push does.
- `registerSignInFlagFollower` (authState.ts) is registered once at boot in `initStateSubscriptions`, after the snapshot is
  hydrated, next to `registerLibraryStoreFollowers`, and is never disposed.
- The Library's Steam sync notice now reads the verdict through
  `collectSignInInputs({ steamUsername }, signInProbeOutcomes).steam.expiredFlag`, with `signInProbeOutcomes` from
  `useAuthState`, so it hides on the same redraw that shows the expired row. That removed the last renderer read of a flag
  key outside `signInInputs.ts`.
- The module doc of `signInInputs.ts` and the comment over the outcome listener in `registerAuthListeners` now say the
  outcome push can reach the renderer before its flag.

Humble is not followed: its flag reaches the renderer on `source` from auth state, in its own push.

Evidence (run on Windows). Before the fix, the new `signInFlagFollower.test.ts` had the control case passing (the snapshot
holds the flag and the outcome map is never re-committed) and the other eight cases failing with
"registerSignInFlagFollower is not a function". G6 in `librarySyncNoticeSource.test.ts` failed against the real file with
"G6 FAILED: steamCredentialsMissing is not read as collectSignInInputs({...}, signInProbeOutcomes).steam.expiredFlag".
After: `signInFlagFollower` 9 passed; with the five sign-in and follower suites beside it 81 passed (72 before, all
passing); the six boot-wiring suites 121 passed (121 before); the 23 Library suites 480 passed (478 before, the two new
ones being G6 and RED 5). `pnpm codecheck` and `pnpm find-deadcode` exit 0.

Owed, not run: the live check, on any OS. Let a Steam credential expire (or empty its Keychain slot on a signed-in account)
and watch the Library sign-in row appear at once, without a Refresh. An Epic, GOG or Amazon expiry is the same check.
