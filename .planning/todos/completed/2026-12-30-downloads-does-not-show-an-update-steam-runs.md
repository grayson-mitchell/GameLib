---
created: 2026-12-30
title: Downloads does not show an update that the Steam client runs by itself
area: downloads
severity: minor
platform: any
ready: live-gate
files:
  - src/frontend/screens/DownloadManager/index.tsx
  - src-tauri/crates/gamelib-steampoll/src/client_updates.rs
---

## Problem

Asked for by the live checks of quick 261227-hqg and answered by the operator on macOS on 2026-12-30: while Steam was
updating Project Zomboid, GameLib's Downloads page did not show it. The "Steam is updating" notice tells the user to
press Play when the update finishes, but nothing in GameLib shows how far it is.

An install handed to Steam is similar: it leaves GameLib's queue at once, listed as finished, while Steam downloads it.

## Solution

**Decided by the operator on 2026-12-31:** show every update Steam runs, under "Managed by Steam" on the Downloads page.
Pausing stays in Steam.

**Built in quick 261231-gjo (2026-12-31).** Every 5 s GameLib reads the new part of Steam's `content_log.txt` and the
manifests of the games it names. Both must say the update runs, because the manifest alone reads the same while an update
runs, is paused, or was cut off by quitting Steam. An update handed to Steam from GameLib is listed too; an install handed to
Steam already was. Only the live checks are left.

**Live checks** (macOS first, a restarted `pnpm tauri:dev`; Windows and Linux are unproven):

1. An update Steam starts by itself shows on the Downloads page within about 10 s, and its percent moves.
2. Pausing it in Steam removes the row within about 20 s, and resuming brings it back.
3. Quitting Steam in the middle removes the row within about 10 s.
4. While the row is there, Play on that game works as before.
5. When it finishes, the row and the update badge go, the game page shows the new version, and there is no toast or
   notification.
6. An update started from GameLib and handed to Steam shows with a Cancel. After Cancel, the game comes back with the note and
   no button.
7. GameLib started in the middle of a Steam update shows the row. The percent may be too low.
8. Quitting GameLib with a row up leaves no `nettop`, and `gamelib.log` names nothing still running at the exit deadline.

## Resolution

2026-12-31, quick task 261231-gjo. The operator ran the live checks on macOS with Project Zomboid (beta branch switched and
back) and reported that all pass, except that the percent was far from Steam's: 14 % where Steam said about 80 %. Most of
that update was reused from the installed files, and GameLib counted the download only. Fixed in `2d036f28ab`. A look at the new
percent, and Windows and Linux, are in `2026-12-31-live-checks-of-steam-update-rows.md`.
