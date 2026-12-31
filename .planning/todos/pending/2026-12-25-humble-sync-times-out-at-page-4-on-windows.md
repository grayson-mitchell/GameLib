---
created: 2026-12-25
title: Humble sync on Windows never finishes; it times out at library page 4, so Humble Keys stays empty
area: humble
severity: major
platform: windows
ready: blocked
files:
  - src/frontend/screens/Humble/Keys/index.tsx
---

## Problem

99-20 Sitting W, items 22 and 42. The Humble sign-in is healthy (`sign-in outcomes: … humble:healthy …`), no window shows,
but every "Sync now" ends after 15+ s with the toast "Couldn't refresh your Humble library" and Humble Keys reads "No Humble
keys yet". Log, on 0.16.0 and the same on 0.15.6:

```
Humble library: page 2 got no answer after 8 s, asking again in a fresh page
Humble library: page 3 got no answer after 8 s, asking again in a fresh page
WARN: humble: Humble library: page 4 failed: action failed: timeout
WARN: humble: Humble sync: library fetch threw (transient), cache untouched: action failed: timeout
```

`store_cache/humble_library.json` has been empty since 2026-11-11 and `humble_sync.json` has no `syncedAt`
(`syncError=network`), so on this machine the sync has not succeeded for six weeks. Not a loss over the upgrade.

## Next

Reproduce on Windows with the hidden-window action log (WebView2). Find why each page after the first needs a fresh page and
why page 4 times out: answer size, the 2 MB address limit, the referrer (94-VALIDATION.md). Related display fault:
`2026-12-25-humble-banner-shows-data-from-ago-without-a-time.md`.

Re-filed 2026-12-31: a fault to reproduce on the Windows machine, not a check of a fix.
