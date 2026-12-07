---
created: 2026-12-08T00:00:00.000Z
title: "Remove the global Humble Bundle session-expired toast: the per-screen banners and the Login tile already cover every Humble surface"
area: humble
files:
  - src/frontend/components/UI/HumbleExpiryToast/index.tsx (the toast, `HumbleExpiryToast`, and its rearm path)
  - src/frontend/components/UI/HumbleExpiryToast/__tests__/humbleExpiryToastSuppression.test.tsx
  - src/frontend/components/UI/NoticeStack/index.tsx (where the toast is mounted)
  - src/frontend/dev/noticePreview.ts (the dev preview that lists it)
  - src/frontend/screens/Humble/Keys/index.tsx (`humbleExpiredBanner`, kept)
  - .planning/phases/94-humble-bundle-and-shortcuts/94-HUMAN-UAT.md (item 6 and `### Re-run record (94-37)`)
severity: minor
platform: any
ready: code
---

## Problem

Found in the 94-37 live run (item 6, 2026-12-08), outside the item's scoring. On a vault-only Humble session the
first launch showed three prompts for the one fact "the Humble session expired": the global `Humble Bundle session
expired` toast with Reconnect, the Keys screen's `Your Humble Bundle sign-in expired` banner with Reconnect, and a
banner on the Library screen. The operator found the toast redundant next to the banners.

## Decision (operator, 2026-12-08, during R6 and R7)

Drop the toast entirely. The per-screen banners cover every place Humble is used, and the Login tile's reconnect state
covers the account itself.

## Wanted

1. Remove `HumbleExpiryToast` and its rearm path (the code that re-arms the toast after a Reconnect or a later expiry),
   its mount in the notice stack, its dev-preview entry and its tests.
2. Keep the Keys screen's `humbleExpiredBanner`, the Library screen's banner and the Login tile's reconnect state as
   they are; they are the surfaces the decision relies on. The Rust side (the probe latching `expired` and pushing the
   signed-out state) is unchanged: it is what the banners read.
3. Drop the toast's i18n strings if nothing else uses them, and check the notice-stack tests and any hardcoded-string
   or locale gate that names the toast.

## Notes

Not part of 94-37, which changed no code. Branch (a) of item 6 passed with the toast present; the expired notice was
only one of the three surfaces observed, and the Keys banner with Reconnect alone meets item 6's `expected:` text for
the surfacing half.
