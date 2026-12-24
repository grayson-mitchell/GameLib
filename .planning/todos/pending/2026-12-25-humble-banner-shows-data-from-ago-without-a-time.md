---
created: 2026-12-25
title: The Humble refresh banner reads "showing data from ago" with no time when no sync ever succeeded
area: humble
severity: minor
platform: any
ready: code
files:
  - src/frontend/screens/Humble/Keys/syncAge.ts
  - src/frontend/screens/Humble/Keys/index.tsx
---

## Problem

99-20 Sitting W, item 22. After a failed sync the banner read "Couldn't refresh - showing data from ago". `humble_sync.json`
has no `syncedAt`, so the age is empty and the sentence loses its time.

## Fix

When there is no last successful sync, show a sentence without an age (for example "Couldn't refresh. No keys have been
loaded yet."), with a new locale key. Test: a sync state with `syncedAt` empty renders no "from ago".
