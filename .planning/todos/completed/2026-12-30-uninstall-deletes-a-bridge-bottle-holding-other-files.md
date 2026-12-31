---
created: 2026-12-30
title: "Uninstall deletes a game's bridge bottle without warning when it holds more than the game"
area: steam
severity: medium
platform: macos
ready: code
files:
  - src-tauri/crates/gamelib-steambridge/src/maintenance/uninstall.rs
  - src-tauri/crates/gamelib-engine/src/bottles/remove_bridge.rs
---

## Problem

Uninstalling a bridge game removes its own `GameLibSteamBridge-<appid>` bottle. The safety guard refuses when another install that
GameLib knows about sits inside, but a modded copy the user made there and never added to GameLib is deleted with the bottle, with no
specific warning. Adding the copy only to Steam does not protect it. Saves that exist only in the bottle go too. Found by reading the
code (quick 261230-l5r), not reproduced.

## Solution

Before the bottle is deleted, look for content beyond the game GameLib installed (another folder under `steamapps/common`, a game folder
elsewhere on `drive_c`) and warn in the uninstall confirmation, naming what was found. Offer to keep the bottle. An unreadable bottle
warns too. "Remove all Steam installs" should use the same check.

## Progress

2026-12-31, quick 261231-cdj (`b8101140a5`, `59f60d3df4` and the commit that moved this file): both boxes, Uninstall and "Remove all
Steam installs", name what else is in the bottle or say that it could not be checked, and offer to keep the bottle. The bottle is scanned
again right before it is deleted, and one that holds more than was shown stays. An install dead end deletes only a bottle that holds
nothing but the game. Saves are not detected: whenever the bottle goes, the box says that saves in it go.

Live checks are owed, none was run: (1) open the uninstall box for several real bridge games, note anything normal that is listed, close
with No; (2) in a throwaway bridge game with an extra folder in `steamapps/common`, uninstall with the bottle kept, look that the folder is
there, reinstall; (3) add a folder while the box is open, press Yes, look for the notice and that nothing went; (4) the same box in
"Remove all Steam installs".

2026-12-31, review fixes (`cfe5dddcf4`, `266b121097`): a game lying directly in a folder of a bottle user was not named and is now; a
damaged manifest, a part-way delete and an unfinished update no longer give a wrong answer; a bottle kept or refused for what it holds
says so; the texts name the bottle's folder on disk instead of CrossOver. The live checks above are still owed.

2026-12-31, merged as `af9968a1e5`. The finished scan was run read-only over the 36 real bridge bottles on this Mac: nothing listed in any.
The checks in the app itself are still owed.
