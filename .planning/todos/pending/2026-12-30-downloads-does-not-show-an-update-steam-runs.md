---
created: 2026-12-30
title: Downloads does not show an update that the Steam client runs by itself
area: downloads
severity: minor
platform: any
ready: human
files:
  - src/frontend/screens/DownloadManager/index.tsx
  - src-tauri/src/downloads_steam.rs
---

## Problem

Asked for by the live checks of quick 261227-hqg and answered by the operator on macOS on 2026-12-30: while Steam was
updating Project Zomboid, GameLib's Downloads page did not show it. The "Steam is updating" notice tells the user to
press Play when the update finishes, but nothing in GameLib shows how far it is.

An install handed to Steam is similar: it leaves GameLib's queue at once, listed as finished, while Steam downloads it.

## Solution

To be decided by the operator: show Steam's own downloads in the Downloads page, without GameLib's pause and cancel, or
leave them to Steam and say so in the notice. The game's manifest holds `BytesToDownload` and `BytesDownloaded`, but on
macOS Steam did not rewrite them while it was downloading, only when the update started, paused or ended.
