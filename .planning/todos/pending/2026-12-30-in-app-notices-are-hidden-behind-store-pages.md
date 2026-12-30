---
created: 2026-12-30
title: In-app notices are hidden behind an open store page
area: ui
severity: medium
platform: any
ready: code
files:
  - src/frontend/components/UI/NoticeStack/index.tsx
  - src/frontend/components/UI/NoticeStack/index.scss
  - src/frontend/screens/WebView/useStoreEmbedHost.ts
  - src/frontend/screens/WebView/index.tsx
---

## Problem

Seen live on macOS on 2026-12-30 (check 6 of quick 261227-hqh), with the frameless window off. After a Verify, its notice
could be seen on GameLib's own pages (search, deals, redeem a key), but not on the Steam, Epic, GOG and Amazon store
pages. On the Epic page it showed only at first, probably until the page had loaded.

A store page is a native browser view laid over the window. The notices are part of GameLib's own page (`.noticeStack`,
fixed at the bottom right), so the store page covers them whatever their `z-index`. `useStoreEmbedHost` hides the store
page for dialogs (`useStoreEmbedSuppressed`), but nothing does so, or makes room, for a notice.

- Every notice in `AppNoticeStack` is affected, including the ones that report data that could not be saved.
- With the frameless window on, the notice was reported as visible over the store page earlier the same day. It is not
  known whether that page had finished loading, so check both settings.
- Windows and Linux were not checked.

## Solution

Make the store page leave room while a notice is shown: shrink its slot, so that the notice has a strip of its own at the
bottom. The slot's size already drives the native view. Hiding the whole page, as for a dialog, would be worse: a notice
does not block and can stay up until it is dismissed.

Settle this together with `2026-12-30-verify-results-are-announced-in-different-places.md`.

Re-filed 2026-12-31: not fixed yet, so it is code work. The Verify todo named above is done (quick 261231-eq7). After the fix, look at a
notice over a store page with the frameless window on and off, and on Windows and Linux; that also covers check 6 of 261227-hqh.
