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

## Resolution

Recorded 2026-12-20. Quick 261212-9us did this work on 2026-12-12 but did not link this todo. It made three commits:

- `c605838f4f` deleted the toast component, its scss and its suppression test (which held the rearm path), and removed
  it from `AppNoticeStack`. It also dropped the toast from the stylesheet gate, the i18n gate scope, the fork-touched
  list and the DI ceilings shard.
- `d9b94d1e16` dropped `humble()` from the dev notice preview and deleted the three English catalogue keys.
- `58c749faeb` reworded the comments that pointed at the deleted component.

How the three "Wanted" items were met:

1. The component, the rearm path, the mount, the dev-preview entry and the tests are removed.
2. The Keys screen's `humbleExpiredBanner`, the Library sign-in banner (`LibrarySignInNotice`) and the Login tile's
   `login.humble_reconnect` state are kept. The Rust probe is unchanged.
3. The three i18n keys are deleted, and the gates that named the toast are updated.

Re-checked at `4ec3376da0`:

- `src/frontend/components/UI/HumbleExpiryToast` does not exist.
- The component name appears in no file under `src` or `meta`.
- The keys `login.humble_expired_title`, `login.humble_expired_body` and `login.humble_reconnect_short` appear in no
  file under `src`, `meta`, `public` or `src-tauri`.
- `noticePreview.ts` has no `humble()` entry.
- `humbleExpiredBanner` is rendered in the Keys screen, and `login.humble_reconnect` on the Login tile.
- Seven focused jest suites (notice stack, dev preview, Keys, Library and Login) pass, 131 of 131 tests.

Quick 261220-gsy made no code change.
