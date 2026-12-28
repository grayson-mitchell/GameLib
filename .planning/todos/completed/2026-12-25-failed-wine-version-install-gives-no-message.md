---
created: 2026-12-25
title: A Wine or Proton version that fails to install ends without any message in the Wine Manager
area: wine
severity: medium
platform: any
ready: code
files:
  - src-tauri/src/wine_dispatch.rs
  - src/frontend/screens/WineManager/components/WineItem/index.tsx
resolved: '2026-12-27, quick 261227-hqh: fixed and verified in code; live checks are in 2026-12-27-live-checks-of-batch-261227-hqd.md'
---

## Problem

99-20 Sitting L, item 75, on 0.16.0 (Linux). `Proton-CachyOS-latest` downloaded and then failed while unpacking
(`Installation of Proton-CachyOS-latest failed: extract` in the log). The user saw the bar reach its end and no message, and took
it as installed. The version's record has no `isInstalled`. The user expects a toast at the least.

`WineItem` only writes a rejected install to the log (`.catch` with `logError`). Seen on Linux; that code is shared.

## Next

Show a notice when an install fails, naming the version and the step, and leave the row plainly not installed. New text goes into
`gamelib.json`. Why the unpacking failed: `2026-12-25-epic-and-gog-helpers-die-inside-the-appimage-pythonhome.md`.
