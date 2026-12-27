---
created: 2026-12-27
title: Live checks of the download, GOG, Steam launch and failure-message fixes (batch 261227-hqd)
area: testing
severity: medium
platform: any
ready: live-gate
files:
  - .planning/quick/261227-hqe-downloads-fix-three-todos-in-planning-todos-pending-read-eac/261227-hqe-SUMMARY.md
  - .planning/quick/261227-hqf-gog-fix-three-todos-in-planning-todos-pending-read-each-in-f/261227-hqf-SUMMARY.md
  - .planning/quick/261227-hqg-steam-launch-fix-three-todos-in-planning-todos-pending-read/261227-hqg-SUMMARY.md
  - .planning/quick/261227-hqh-silent-failures-fix-three-todos-in-planning-todos-pending-re/261227-hqh-SUMMARY.md
---

## Problem

The fixes are merged and pass the automated tests on a Mac. None has run in the app, and nothing has been built on Windows or Linux yet.
The full steps are under "Owed live checks" in the four summaries; this is the list to tick off.

## Windows

- [ ] Two GOG or Epic downloads: pause the running one, the other starts; Resume waits its turn (hqe 1)
- [ ] Remove a paused download, once keeping and once deleting its files (hqe 2)
- [ ] Pause and resume a GOG download to the end; send its install.log if it ends within seconds (hqe 3)
- [ ] Two GOG games with the same redistributables; then pause the redistributables with an Epic download behind (hqe 4, 5)
- [ ] GOG game moved by hand: "Wrong folder?" takes its folder and refuses the one above. Do not uninstall to test (hqf)
- [ ] No GOG name or id in gamelib.log after a game with Comet (hqf)
- [ ] Play a Steam game with an update over 90 s, also with the update paused in Steam (hqg 1, 2)
- [ ] Play with Steam signed in to an account without the game (hqg 3)
- [ ] Last played after a Steam game says "this minute" (hqg 4)
- [ ] Open the page of a running GOG game, Balrum if possible (hqh 1)
- [ ] Verify an intact and a damaged Epic game, a damaged GOG game, an Amazon game, and Epic while Epic downloads (hqh 2 to 4)

## macOS

- [ ] Pause and resume with one Steam bridge game and one other download (hqe 1)
- [ ] Wi-Fi off and on with a paused and a running download; a download queued while offline (hqe 2, 3)
- [ ] Quit and restart with paused and waiting downloads, a Steam one included (hqe 4, 5)
- [ ] Pause a download that the Steam client runs, with another waiting: do both run? (hqe 6)
- [ ] The update notification names the Steam game (hqe 7)
- [ ] GOG signed in for over two hours: no 401 blocks in gamelib.log (hqf; Windows will do instead)
- [ ] GOG game moved by hand, and the Comet log lines (hqf)
- [ ] Steam updating, wrong account, a game that runs outside its folder, `LastPlayed` against the clock (hqg)
- [ ] Verify: Epic, a Steam bridge game, a native Steam game, offline, and the notice over a store page (hqh 5 to 7)

## Linux

- [ ] Pause and resume, and a resumed GOG download, with a native Linux GOG game (hqe)
- [ ] "Wrong folder?" with a native Linux GOG game, and with one that has a DLC: the stricter folder check must not refuse it (hqf)
- [ ] The Comet log lines (hqf)
- [ ] Steam updating, wrong account, `LastPlayed` against the clock (hqg)
- [ ] A Proton install that is cut off, and one on a full disk; the Verify notice in game mode (hqh 8, 9)
