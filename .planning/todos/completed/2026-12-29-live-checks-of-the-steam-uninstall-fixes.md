---
created: 2026-12-29
title: "Live checks: Steam uninstall hand-over, folder retry, running check and cancelled downloads (quick 261228-ue7)"
area: steam
severity: medium
platform: any
ready: live-gate
files:
  - src-tauri/crates/gamelib-steamlaunch/src/uninstall_route.rs
  - src-tauri/crates/gamelib-steaminstall/src/uninstall.rs
  - src-tauri/crates/gamelib-steampoll/src/acf_copies.rs
  - src-tauri/crates/gamelib-downloads/src/actor.rs
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

Quick 261228-ue7 changed who uninstalls a Steam game on Windows and Linux. It is tested with stand-ins for Steam only: no real Steam
client has been asked, and nothing has run on Windows or Linux.

## Checks

Since quick 261231-g7a GameLib's box always opens first, and says "Steam asks you to confirm next" when Steam does the uninstall.

Start the app with `pnpm tauri:dev`. Use small Steam games that can be installed again. Leave "Delete Steam games directly in GameLib" on
unless a check says otherwise.

**Windows and Linux, on each**

1. Steam running and signed in. Uninstall from the game page: GameLib's box says that Steam asks next, then Steam's window asks. Accept both: the game leaves
   GameLib, and Steam no longer lists it as installed, without a restart. (The reported bug: Steam kept listing it.)
2. The same from the library card's right-click menu.
3. Press Cancel in Steam's window: the game stays installed, and after about two minutes GameLib says "Steam didn't
   uninstall ...". Known and kept.
4. Steam closed. Uninstall: GameLib's box says that it deletes the files, and Yes can be pressed only once it says so. Accept: the folder
   under `steamapps/common` and the manifest are gone. Start Steam: it does not list the game as installed.
5. Start the game from Steam, leave it running, uninstall in GameLib: "... is running. Quit it, then uninstall again.", no Steam window.
6. Open GameLib's box with Steam closed, start Steam while the box is open, then accept: Steam's window asks as well.
7. Steam at its login screen: accept GameLib's box. Write down what Steam does. Expect the notice after two minutes.
8. A game that GameLib installed while Steam was running and that Steam has not picked up: GameLib asks and deletes it.
9. Setting off, Steam closed: after GameLib's box, Steam starts and asks.
10. Settings, the (i) of the setting: "While Steam is closed, GameLib asks you ...".
11. Click Uninstall twice quickly while Steam runs: one box, and after Yes one Steam window, no "Uninstall failed".

**Windows, Steam closed**

12. Keep a file of an installed game open in a program that locks it, then uninstall: it fails after about a second with today's message,
    `gamelib.log` names the file, and the game is still listed. Close the program and uninstall again: it is removed.

**Linux**

13. The same as 12, but take the write permission from a folder inside the game (`chmod a-w`): an open file does not block a delete there.
14. Steam from Flatpak or Snap, if in use: repeat 1. If Steam runs and GameLib's box says that it deletes the files, write that down.
15. After 4: `steamapps/compatdata/<appid>` and `steamapps/shadercache/<appid>` are still there. Intended.

**macOS**

16. Steam running and signed in, setting on: GameLib's box, then the helper removes the game, as before. From the card's menu too.
17. Setting off: GameLib's box, then Steam's window, also from the card's menu.
18. Install two small Mac Steam games and start both. Uninstall the one with the higher app id (the number in its store address): "... is
    running. Quit it, then uninstall again." Quit both and uninstall one: it is removed.

**Any one system**

19. Start a Steam install, pause it, cancel it: Downloads lists it as canceled. The same with a GOG, an Epic and an Amazon game.
20. Start one download and queue a second behind it, cancel the second: it leaves no entry.
21. Start a download, quit GameLib and start it again, cancel the download that it offers to resume: listed as canceled.
22. Cancel a running download: listed once.
23. Cancel a download, start the same one again, and remove the old canceled row: the new download goes on.

**When it happens**

24. The "directory not empty" failure can not be made on demand and its cause is unknown. The next time an uninstall takes a second longer
    or fails, look in `gamelib.log` for the warning with the app id and "files left". The first time it worked 12 seconds later, so one
    second may turn out to be too short.
