---
created: 2026-12-30
title: In-app notices are hidden behind an open store page
area: ui
severity: medium
platform: any
ready: blocked
files:
  - src/frontend/components/UI/NoticeStack/index.tsx
  - src/frontend/components/UI/NoticeStack/index.scss
  - src/frontend/screens/WebView/index.css
  - src/frontend/screens/WebView/useStoreEmbedHost.ts
  - src/frontend/components/UI/NavShell/StoreEmbedSuppressionContext.tsx
---

## Problem

Seen live on macOS on 2026-12-30 (check 6 of quick 261227-hqh), with the frameless window off. After a Verify, its notice
could be seen on GameLib's own pages (search, deals, redeem a key), but not on the Steam, Epic, GOG and Amazon store
pages. On the Epic page it showed only at first, probably until the page had loaded.

- Every notice in `AppNoticeStack` was affected, including the ones that report data that could not be saved.
- With the frameless window on, the notice was reported as visible over the store page earlier the same day. It is not
  known whether that page had finished loading, so check both settings.
- Windows and Linux were not checked.

A store page is a native browser view laid over the window. The notices are part of GameLib's own page (`.noticeStack`,
fixed at the bottom right), so the store page covers them whatever their `z-index`.

Cause, read in the code and not reproduced live: every notice did hide the store page through
`useStoreEmbedSuppressed`, but the hide was lost when the page opened afterwards.

- `WebView/index.tsx` gets its slot through a callback ref and state, so the suppression effect sent its hide before the
  slot existed. The slot arrived on the next render and `storeEmbedOpen` followed, and an open always shows
  (`src-tauri/src/store_embed/open.rs`; Epic's `open()` in `epic_embed_state.rs` clears `user_hidden`).
- On an Epic <-> other store switch on macOS during a hold, the hide was sent right after the open, but Rust runs each
  embed call on its own worker thread, so the hide could land before the open's show.

## Solution

Done on 2027-01-02 (quick 270102-ff3), tested in jsdom only, which has no layout engine and no native view:

- `3c619b6167` (test types in `9eef7d3d1e`): the notice stack publishes `--notice-strip-height` and the store page's
  container leaves that strip free, so the page ends above the notices. The stack is capped at half the window height and
  scrolls beyond that.
- `a6f6d47027`: an open that resolves during a hold is followed by a hide, so a page cannot lie over a dialog.
- `67bed2b8c1`: the notices no longer hide the store page. Dialogs, dropdowns, the tour and the login screens still do.

Windows: passed live on 2027-01-02, by the operator with one run of `notices.mjs` (below): the notices could be read under every
store page, and the store page stayed off the About box. That run does not open the tour or shrink the window.

`ready: blocked` since then: nothing is left to do on Windows, and the rest needs a Mac or a Linux machine.

What remains is looking at it live on macOS, with the frameless window on and off, and on Linux. Do each item on both:

- Arrive at each store page with a notice up: the page ends above the notice, and the notice can be read and dismissed.
- A notice appears while a store page is open: the page shrinks, and grows back when the notice leaves. Judge whether the
  movement is acceptable.
- Several notices at once, in a small window: the stack scrolls at half the window height, by wheel and by scrollbar.
- Open a store page while a dialog or the tour is up: the page stays hidden, then shows when it closes.

Quick way: `node notices.mjs` in `.planning/spikes/100-debug-driver-display-awake/` goes through all four in about a minute and
says what to look at (its README tells how to start GameLib for it). By hand: a dev build can raise notices from the console with `__gamelibNotices.readOnly()` and `__gamelibNotices.all()`. This list
covers check 6 of 261227-hqh and the store-tab half of row H7 in `.planning/LIVE-CHECKS.md`.
