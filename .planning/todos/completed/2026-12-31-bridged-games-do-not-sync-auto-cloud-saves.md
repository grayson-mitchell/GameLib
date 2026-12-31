---
created: 2026-12-31
title: "Bridged games do not sync Auto-Cloud saves, and GameLib does not say so"
area: steambridge
severity: major
platform: macos
ready: live-gate
files:
  - native/steam-bridge/helper/gamelib_cloudsync.h
  - src-tauri/crates/gamelib-steambridge/src/helper/cloud_sync.rs
  - src-tauri/crates/gamelib-steambridge/src/head/notices.rs
  - src/frontend/screens/Game/GamePage/components/bridgeRouteDisplay.ts
  - public/locales/en/gamelib.json
---

## Problem

Steam syncs some games by folder (Auto-Cloud): the developer lists folders and file patterns, and Steam copies them before and
after play. The game makes no API call for it. Quick 261230-vn4 wired the other kind, `ISteamRemoteStorage`, only.

In a bridged game the Auto-Cloud files go to the wrong place. Portal (400) is the known case, seen 2026-12-30 and 2026-12-31:

- 18 of its 19 cloud files are Auto-Cloud, including every save: root `GameInstall`, path `portal/save`, patterns `*.sav`
  (sibling `tga`) and `bonus_maps_data.bmd`.
- Steam puts them in its own `steamapps/common/Portal/portal/save`, not in the bridge install, and looks for new saves there on exit.
- So the bridged game does not see the cloud saves, and saves made in it are not uploaded.

GameLib does not tell the player. The launch download reports success, so there is no notice, and the game page only says
"Some Steam features do not work for this game via the bridge."

## To settle first

- Sync them, or only say on the game page that these saves do not sync. The message is the smaller job and could go first.
- How to read a game's Auto-Cloud rules: most likely the `ufs` section of its Steam app info. Not checked.
- How to join the two folders: copy in before launch and out after exit, or link one to the other. Not tried.
- Other roots than `GameInstall`, such as Documents or AppData, live inside the bottle on the bridge. Steam's rules for a Mac may
  differ from the Windows ones or leave the files out. Not looked at.
- Games that use both kinds, as Portal does.

## Do not lose saves

- Do not delete a folder Steam has synced. Its exit sync may read the missing files as a removal and delete them from the cloud.
- Spike 099 used `SynchronizeApp` flag 0 only. Flag 2 (`AutoCloud_Launch`) writes the launch record that lets the exit sync look
  for added and removed files, so an empty folder could then count as a removal.
- Bridge installs may already hold saves that never synced. Copying cloud files over them would lose those, so the first sync
  needs a conflict rule. GameLib does not settle conflicts by itself (user decision, 2026-12-30).

Evidence: `.planning/spikes/099-steam-cloud-launch-download/README.md`. Earlier work:
`.planning/todos/completed/2026-12-30-bridged-games-have-no-steam-cloud.md`.

## Done when

A bridged Auto-Cloud game loads a save made on another machine, and a save made in it reaches that machine. Or, if it is not built,
the game page says that this game's saves do not sync.

## Closed 2026-12-31 (quick 261231-f3g), message only

The user chose the message, not syncing. The game page's Steam route tooltip now says that a bridged Auto-Cloud game's saves do
not sync. Code: 9718af3225. A look at it in the running app is still owed. Syncing the saves:
`.planning/todos/pending/2026-12-31-sync-auto-cloud-saves-of-bridged-games.md`.
