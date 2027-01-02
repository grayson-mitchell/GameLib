# Live checks

The one list of checks that need the running app. Merged on 2026-12-31 (quick 261231-vh8) from 21 todos and the checks that recent task
summaries still owed. **New live checks become rows here, not new todo files.**

## How to use it

- **Mac, Win, Linux:** `open`, `pass`, `fail`, or `–` (not needed there). Write the result in the cell, and evidence under Results.
- **Who:** `auto` = a script can do and check it. `click` = you act in GameLib or Steam, a script prepares it and reads the logs and files.
  `eyes` = only a person can judge it. A script can drive the
  app's own page on macOS and Windows (spike 100, `.planning/spikes/100-debug-driver-display-awake/`). On Windows scripts also quit GameLib and operate its
  boxes and folder picker (`quit-box.ps1`). Not tried: Linux, and those on macOS. Read `auto` as `click` where a row needs one of them.
- **From:** the source, listed at the end. Its file holds the full steps and the exact texts and log lines.
- A failure gets a todo of its own. Fix failures as one batch, then run only their rows again.
- Run every row of one system on one commit. Use games that can be installed again, and agree on them with the operator first.
- Restart `pnpm tauri:dev` after each merge. Under it, macOS can hide notifications; read `notify():` in `gamelib.log`.

## A. Start, accounts and windows

| # | Do | Expect | Mac | Win | Linux | Who | From |
|---|---|---|---|---|---|---|---|
| A1 | Start with Steam games installed and the Steam app closed | `CM logon mode=anonymous`, then `pics=ok` in `gamelib.log` | pass | pass | open | auto | c3j |
| A2 | Same start, signed in to Epic and Amazon | `legendary.log` and `nile.log` are of today with commands and how each ended, the older ones are `.old`, and no name, id or tool output is in them | pass | pass | open | auto | c3i 2 |
| A3 | Same start, then open a library | No console window appears | – | pass | – | eyes | wfx |
| A4 | Language list on the sign-in screen and in Settings | Windows: names only. Mac and Linux: flags | open | pass | open | eyes | c3e 2 |
| A5 | Manage Accounts; sign out of Epic and in again | One Epic tile, and the sign-in works | open | pass | open | click | c3e 1 |
| A6 | Sign in to Humble with the second factor | Works, no "refused" message | open | pass | open | click | c3e 4 |
| A7 | Humble with an expired session, dark and light theme | Reconnect and Logout fit in one row; Logout asks first and the log says `Humble disconnect: cleared` | open | – | – | click | c3e 3 |
| A8 | Move Amazon's `.enc` file away, start, refresh; put it back | Reconnect, then Connected | open | – | – | auto | c3e 5 |
| A9 | Sign out of Amazon and in again | `nile.log` has no first name, `Atna` or `Atnr`; `legendary.log` has no Epic or Windows name | – | pass | – | click | c3i 5 |
| A10 | Sign in to Steam and press Refresh | The library loads, with one `CM logon mode=authenticated` | open | – | – | click | c3j |
| A11 | Start with the network off, turn it on after 15 s | The window is usable the whole time; a `CM logon` is followed by a failed step within 12 s | open | – | – | auto | c3j |
| A12 | Covers: start online, then offline, then reconnect | The same covers and game page picture offline; a new cover loads once online | pass | pass | – | eyes | art |
| A13 | Open a store page, go to the Library, close to the tray; then tray Show, tray icon, tray About, and a second start | Each brings the window back | open | pass | – | click | fx4 |
| A14 | After a store page, open a sign-in window | It opens over the main window and gives the focus back | open | pass | – | eyes | fx4 |
| A15 | Stay signed in to GOG for over two hours | No blocks of 401 errors in `gamelib.log` | – | pass | – | auto | hqf |
| A16 | Stay signed in to GOG for over 70 minutes, on a build with `783ab27127` | No 401 at all in `gamelib.log`; a presence report about every 5 minutes, also as the token is renewed | – | pass | – | auto | hoe |

## B. Full disk and failed updates

Use a 4 GB test disk and fill it at about a third of the download. One disk serves all of B.

| # | Do | Expect | Mac | Win | Linux | Who | From |
|---|---|---|---|---|---|---|---|
| B1 | GOG install with a language and a DLC (Windows: one that needs redistributables; Linux: one native and one Windows game) | The message names the disk, not installed, files kept, the row reads "(Failed)" with the arrow and the X | open: only the row and its buttons; the rest passed | open: only a language and a DLC; the rest passed | open | auto | 8i2, c3k |
| B2 | Free the space and press Retry, then Verify | The same choices, X only while it runs, installed, Verify is clean | open: only the choices; the rest passed | open: only a language and a DLC; the rest passed | open | auto | 8i2, c3k |
| B3 | B1 and B2 with Epic (Mac: also a game with a Mac build) | As B1 and B2; Windows: no uninstaller or permission prompt after the failure | open: only a native Mac build, the row and the choices; the rest passed | open: only a DLC; the rest passed | – | auto | 8i2, c3k |
| B4 | B1 and B2 with Amazon; free as much as the whole game needs | As B3; Windows: the setup programs run only after the retry | open: only the row and the choices; the rest passed | pass | – | auto | 8i2, c3k |
| B5 | Look at the arrow and the X in a light and a dark theme | Readable, same size | open | – | – | eyes | c3k |
| B6 | GOG: finish an update that runs the game's setup, then start the game | The update is no longer on offer and the game starts | pass | – | – | auto | 8i2, `55fb5b7d22` |
| B7 | Fill the disk during an Epic and an Amazon update | "Update failed: the disk is full", old version kept, still on offer; works once there is space, and the game starts | open: needs an update on offer | – | – | auto | 8i2 |
| B8 | Epic, after B7: free too little and update again, then Verify | It stops for space; Verify reads all files again and repairs | open: needs an update on offer | – | – | auto | 8i2 |
| B9 | Update an Amazon game in a folder of your choice, with one settings file changed | Finished, files in that folder, nothing under `~/Games/nile` | open: needs an update on offer | – | – | auto | 8i2 |
| B10 | Auto-update on: cancel a GOG or Epic update | The badge stays, it does not start again, the log says "already attempted this session"; starting it by hand works | open | – | – | auto | f25 |
| B11 | Install a Proton version that is cut off, then one on a full disk | The notice names the version and the true reason; the row reads "Installation Failed" | – | – | open | auto | hqh 8 |
| B12 | Update a native Linux GOG game, once with the network off | It updates; with the network off it fails and its files are still there | – | – | open | auto | fx4 |

## C. Downloads queue

| # | Do | Expect | Mac | Win | Linux | Who | From |
|---|---|---|---|---|---|---|---|
| C1 | Two GOG or Epic downloads (Linux: a native GOG game): pause the running one, then Resume | The other starts; Resume waits its turn | pass | pass | open | auto | hqe 1 |
| C2 | Remove a paused download, once keeping and once deleting its files | The partial folder is kept or gone, nothing else changes | – | pass | – | auto | hqe 2 |
| C3 | Pause and resume a GOG download to the end | Installed. If it ends within seconds, keep its `install.log` | – | pass | open | auto | hqe 3 |
| C4 | Two GOG games with the same redistributables; then pause the redistributables with an Epic download behind | They run once; the Epic download goes ahead and the GOG game waits for them | – | open: only two games with the same redistributables; the rest passed | – | auto | hqe 4, 5 |
| C5 | GOG, Epic, Amazon: cancel; pause and resume; quit in the middle and start again. Also cancel a paused Steam install | A cancel is listed once as "(Canceled)" with one X; pause and quit never read "(Failed)"; the download carries on | open: only the row labels and the Steam install; the rest passed | – | – | auto | 8i2, c3k, ue7 19, 22 |
| C6 | Quit during a download, start, cancel the one offered | Listed as canceled | open | – | – | auto | ue7 21 |
| C7 | Cancel a download that waits behind another | No entry | open | – | – | auto | ue7 20 |
| C8 | Cancel, start the same one again, remove the old row | The new download goes on | open | – | – | auto | ue7 23 |
| C9 | Let Steam update a game (switch its beta branch) | The row shows within 10 s and moves; pausing or quitting Steam removes it, resuming brings it back; row and badge go at the end. No percent is shown | pass | pass | open | click | gjo |
| C10 | After the patched legendary is pinned: pause an Epic game with a big file (SOMA) in the middle of it and resume; then quit in the middle and start again | `install.log` has "Going on inside 1 half-written file(s)" and a smaller "Download size"; the percent goes on near where it was; Verify is clean | open | pass | open | auto | fij |
| C11 | After the patched gogdl is pinned: pause a GOG game with a big file in the middle of it and resume; then quit in the middle and start again. Linux: a native GOG game | `install.log` has "Going on inside 1 half-written file(s)"; the percent goes on near where it was; Verify is clean | open | pass | open | auto | iwh |

## D. Quit, sleep and moves

| # | Do | Expect | Mac | Win | Linux | Who | From |
|---|---|---|---|---|---|---|---|
| D1 | Move a large game, quit, No; quit again, Yes (Windows: from the tray and with the close button) | One box names the move; No goes on; Yes shows no "move failed" flash, `exit finished` is below 5000 ms; the same move works afterwards | open | pass | open | auto | c3g 1 |
| D2 | Quit during an uninstall (Mac: also a Steam game that GameLib deletes; Windows: Steam closed) | The box names the uninstall | open | pass | – | auto | c3g 2 |
| D3 | Hand an uninstall to Steam, confirm there, quit GameLib | No box, Steam goes on | open | – | – | click | c3g 3 |
| D4 | Start a GOG game from a `gamelib://launch` link, quit GameLib, Yes | No "couldn't start" box | open | pass | open | auto | c3g 4 |
| D5 | Quit with a bridge game and a download running | One box names both | open | – | – | auto | c3g 5 |
| D6 | Run two games, end one, then the other. `pmset -g assertions`, `powercfg /requests`, `systemd-inhibit --list` | One display block, still one, then none | pass | pass | open | auto | c3g 6 |
| D7 | `kill -9` rsync during a move to another disk, check that a temp file is there, then Finish move. Again with Delete leftover | The temp file is gone and every file is there | open | – | – | auto | scz |
| D8 | Move an Epic game with an installed DLC | Not refused, starts, old folder gone, game and DLC have the new path in `installed.json` | open: needs such a game | – | – | auto | 99 #12 |
| D9 | Update an Epic game with an installed DLC | The DLC is updated and no other DLC is downloaded | open: needs such a game | – | – | auto | fx4 |

## E. Uninstall

| # | Do | Expect | Mac | Win | Linux | Who | From |
|---|---|---|---|---|---|---|---|
| E1 | Steam running: uninstall from the game page, box ticked to erase settings, accept both | Gone from GameLib and Steam, badge gone within seconds, the settings file is gone | – | pass | open | click | ue7 1, c3h 3, g7a |
| E2 | The same from the card's menu | As E1 | – | pass | open | click | ue7 2 |
| E3 | Cancel in Steam's window | Still installed, settings kept; after two minutes "Steam didn't uninstall ..." | – | pass | open | click | ue7 3, g7a |
| E4 | Accept in Steam only after three minutes, then click into GameLib | The badge goes within a minute | – | pass | open | click | c3h 4 |
| E5 | Steam closed: uninstall. Then start Steam | Folder and manifest gone, Steam does not list it. Linux: `compatdata` and `shadercache` stay | – | pass | open | auto | ue7 4, 15 |
| E6 | Uninstall a game that is running | Refused with "... is running"; no Steam window | – | pass | open | auto | ue7 5 |
| E7 | Open the box with Steam closed, start Steam, accept | Steam asks as well | – | pass | open | click | ue7 6 |
| E8 | Steam at its login screen, accept the box | Write down what Steam does; the notice after two minutes | – | pass | open | click | ue7 7 |
| E9 | A game GameLib installed that Steam has not picked up | GameLib asks and deletes it | – | pass | open | auto | ue7 8 |
| E10 | "Delete Steam games directly" off, Steam closed; read the setting's (i) | Steam starts and asks; the (i) says "While Steam is closed, GameLib asks you ..." | – | pass | open | click | ue7 9, 10 |
| E11 | Click Uninstall twice quickly | One box, one Steam window, no "Uninstall failed" | – | pass | open | click | ue7 11 |
| E12 | Steam closed; Windows: a program locks a file. Linux: `chmod a-w` on a folder inside | Fails after about a second, the log names the file, still listed; works once freed | – | pass | open | auto | ue7 12, 13 |
| E13 | A very large game | Note any false "did not start" notice | – | pass | open | click | c3h 5 |
| E14 | Steam from Flatpak or Snap, if in use: E1 | As E1 | – | – | open | click | ue7 14 |
| E15 | Setting on, then off; page and card menu | On: the box, then GameLib removes it. Off: the box, then Steam's window | open | – | – | click | ue7 16, 17 |
| E16 | Start two small Mac Steam games, uninstall the one with the higher app id; then quit both and uninstall | Refused, then removed | pass | – | – | auto | ue7 18 |
| E17 | Uninstall a game of several GB in Steam itself, click into GameLib once | The badge goes by itself within 60 s; note whether `focus reconcile` names it after `uninstalling:` | open | – | – | click | c3h 1, 2 |
| E18 | Open the uninstall box of several bridge games, and "Remove all Steam installs"; answer No | Nothing normal is listed as extra | open | – | – | eyes | cdj 1, 4 |
| E19 | Throwaway bridge game with an extra folder in `steamapps/common`: uninstall, keep the bottle, reinstall | The folder is still there | open | – | – | auto | cdj 2 |
| E20 | Add a folder while that box is open, press Yes | A notice, and nothing is deleted | open | – | – | auto | cdj 3 |

## F. Starting Steam games

F1 to F10 are "Launch without Steam". Only F9 and F10 involve the Mac.

| # | Do | Expect | Mac | Win | Linux | Who | From |
|---|---|---|---|---|---|---|---|
| F1 | A game without DRM (Linux: native), Steam closed: Play, Stop, Play, quit in the game | Starts, Steam stays closed, Playing, both ends are seen | – | pass | open | auto | vij 1, 2, 4 |
| F2 | A game that must run as administrator | Goes through Steam, no "Could not launch" | – | pass | – | click | vij 3 |
| F3 | Proton: a Windows game that has run through Steam; then from a second library with Proton in the first; then once through Steam | Saves are there, no process left, the end is seen; Steam starts it as before | – | – | open | click | vij 5, 6, 7 |
| F4 | A Windows game never run through Steam, then run it once there | No Steam card, then the toggle | – | – | open | click | vij 8 |
| F5 | A game with a Linux build, forced to Proton and started once through Steam | The Windows build starts with its saves; note `platform_override_source` in its manifest | – | – | open | click | vij 15 |
| F6 | A native game started by a script: once online, once offline | Starts both times | – | – | open | auto | vij 16 |
| F7 | A game with Steam DRM; and the settings page of any game | The toggle is off with its reason behind the (i); never an empty Steam card | – | pass | open | auto | vij 9, 13 |
| F8 | A game that closes without Steam, and one that restarts itself through Steam | The offer to play with Steam, note its milliseconds; the notice that Steam started it, and the setting goes off | – | pass | open | click | vij 10, 11 |
| F9 | A before and an after script | Each runs once | pass | pass | open | auto | vij 12 |
| F10 | A Mac game and a bridge game without Steam | Both start as before | pass | – | – | auto | vij 14 |
| F11 | Launch arguments through Steam, such as `-windowed`: allow; allow after 90 s; refuse; one with a space in quotes | Note whether Steam asks each time and what GameLib shows; the argument arrives whole | open | pass | open | click | vqa 1, 2, 3, 7 |
| F12 | Empty arguments; an unclosed quote; a bridge game and a game without Steam with arguments | As before; a notification and Play comes back; they take effect without a question | fail: Steam asks when the game itself calls it (todo of 2027-01-01, now said in the settings: F21); the rest passed | – | – | auto | vqa 4, 5, 6 |
| F13 | Play a game whose Steam update takes over 90 s (Windows: also paused) | "Steam is updating ..."; note `StateFlags` and the byte counts in the manifest | pass | pass | open | click | hqg 1, 2 |
| F14 | Play while Steam still prepares the update | It does not read as "not started" | open | – | – | click | `bebcd66efe` |
| F15 | Play with Steam on an account without the game | The different-account notice after 90 s, no account name in the log | open | pass | open | click | hqg 3 |
| F16 | Play a few minutes and quit; compare `LastPlayed` with the clock | "Last played this minute" | pass | pass | open | auto | hqg 4 |
| F17 | Bridge game with `"missingImports": ["SteamAPI_NotInTheShim"]` planted in its scan: Play twice | Warned before the first start only; the game starts; the log has the reason both times | open | – | – | auto | r7h |
| F18 | Overlooting (3410180), to be installed | `Godot game under CrossOver, disabling nvapi64` in the log and it starts. Then remove its override from the code and the bottle and start it again | open | – | – | auto | vmk |
| F19 | All Will Fall: subscribed Workshop items | Seen in the game (the log line and the Workshop link passed) | open | – | – | eyes | tdo |
| F20 | Install a 32-bit Mac game | Its Windows version is offered once | open | – | – | auto | c3h 6 |
| F21 | Machinarium or another game that uses Steam, Launch without Steam on: type a launch argument, then clear it. Then play with one, Steam running | A note under the field while there is an argument, gone without one; note whether Steam asks about it | open | pass | open | click | idd |

## G. GOG

On Windows, G1 to G4 and D4 are one session with Balrum (1769415595).

| # | Do | Expect | Mac | Win | Linux | Who | From |
|---|---|---|---|---|---|---|---|
| G1 | Install Balrum, decline the prompt, Try again | The banner can be read about 3 s before the prompt; none and no wait on the retry. Note Focus Assist | – | pass | – | eyes | uac 1, 2, 3 |
| G2 | Decline, leave "Setup didn't finish" open for over 8 minutes, then accept | Watchdog paused and re-armed (N above 480), one "Installation Finished", a queued game waits | – | pass | – | click | uac 8 |
| G3 | Play it and open its page; add its shortcuts again | The page stays; the shortcuts show Balrum's icon, Bloody Hell keeps its own | – | pass | – | eyes | hqh 1, c3i 1 |
| G4 | Uninstall it; also remove a DLC in Modify, if a game has one | The banner about 3 s before each prompt; note the program under Show more details | – | pass | – | eyes | uac 4 to 7 |
| G5 | Run a GOG game with Comet | `<redacted>` after `--user-id` and `--username` | pass | pass | open | auto | hqf |
| G6 | Move a game's folder by hand; "Wrong folder?" with its folder, then the one above (Linux: native, and one with a DLC) | Taken, survives a restart, starts; the one above is refused | pass | pass | open | auto | hqf |
| G7 | Change version…: pin an older one, refresh, restart, Modify, unpin | Stays pinned with no update on offer; Modify shows only language and DLC and keeps the version; unpin updates | open | pass | – | auto | c3f 1 to 4 |
| G8 | The version row at the narrowest window | The buttons wrap cleanly | open | pass | – | eyes | c3f 5 |
| G9 | A native Linux game | No Change version… unless pinned; a pinned one can be unpinned | – | – | open | auto | c3f |
| G10 | Wine prefix field: the help link, and the folder button | Underlined, click and Enter open the page; the button opens the prefix | open: only the link | – | open | click | c3f 6, 100 #16 |
| G11 | A game on a beta channel: Disabled, Apply | The normal version, also after an update | open | – | – | auto | fx4 |

## H. Verify

| # | Do | Expect | Mac | Win | Linux | Who | From |
|---|---|---|---|---|---|---|---|
| H1 | Epic: Verify an intact and a damaged game | "All files verified", then the repaired count, also after leaving the page; `legendary.log` has the command and `repair.log` | pass | pass | – | auto | hqh 2, c3i 3 |
| H2 | GOG with a damaged file; Amazon, once with too little space | Repaired; "Finished Repairing"; too little space fails | – | pass | – | auto | hqh 3 |
| H3 | Epic: Verify while another Epic game downloads | "Another task is still running" | – | pass | – | auto | hqh 4 |
| H4 | Amazon: Verify a good game, then with one byte changed | "All files verified"; "Repaired 1 damaged file"; the version stays | pass | – | – | auto | 8i2 |
| H5 | A bottled Steam game with a depot this account cannot read, if there is one | Only part could be checked | – | – | – | auto | 8i2 |
| H6 | Verify and stay; Verify and switch to another app | In-app message only; notification and message with the same words | pass | pass | open | auto | eq7 1, 2, 8 |
| H7 | A real failure while online; and a result while a store tab is in front | "Verify failed" with Retry in the row, no notification. For the store tab see `2026-12-30-in-app-notices-are-hidden-behind-store-pages.md` first | open | – | – | click | eq7 4, 7 |
| H8 | Verify a game Mac Steam owns, with Steam closed | A notification says Steam is checking; judge whether it is welcome | open | – | – | eyes | eq7 5 |
| H9 | Steam Deck game mode, if at hand | The Verify notice shows | – | – | open | eyes | hqh 9 |
| H10 | Amazon: Verify a game with a damaged file and less free space than the whole game, on a build with `fb9a96e1b6` | In the app and in the notification: "There isn't enough free disk space to verify this game. The store needs ... free, the size of the whole game." The Version row says it is the space, with Retry. With that much free, "Repaired 1 damaged file" | – | pass | – | auto | i7p |
| H11 | After gogdl `1.4.1-gamelib.2` is pinned: install a GOG game whose setup changes files of the download (Alan Wake) and Verify it at once | "All files verified"; `unins000.dat` and `Launch Alan Wake.lnk` name the folder of the game | – | pass 2027-01-02 | – | auto | t41 |

## I. Other stores and the game page

| # | Do | Expect | Mac | Win | Linux | Who | From |
|---|---|---|---|---|---|---|---|
| I1 | Sync an Epic game's saves by hand | `--save-path <redacted>` in both logs | – | pass | – | auto | c3i 4 |
| I2 | Launch an Epic game | `args=<redacted N>` and no game output in `legendary.log` | open | – | – | auto | c3i |
| I3 | A GOG, Epic or added game whose first program opens a second and exits | The run stays open until the whole game ends | – | – | – | auto | 99 A7 |
| I4 | The Epic overlay in a game (Trash Goblin was used on Linux) | It opens | – | pass | – | eyes | 99 #44 |
| I5 | Install, play and uninstall an Amazon game; can share B4 | Works, output read correctly | – | pass | – | click | 99 #48 |
| I6 | Install PowerShell 7, run the installer signature test | It reads a signed program | – | pass | – | auto | 99 #50 |
| I7 | GameLib in Windows Sandbox, without the Visual C++ runtime | The Visual C++ box appears | – | open | – | eyes | 99 #40 |
| I8 | Optional content while idle, during Verify and while the game runs | Settles; greyed with its reason | open | – | – | click | 100 #22 |
| I9 | Show in Steam off while Steam keeps an entry of that name | The switch goes back on with its message | open | – | – | click | 100 #24 |
| I10 | An Epic game's EOS overlay switch | Installs on first use after a question | – | – | open | click | 100 #18 |
| I11 | Set the date some years ahead, then open the page of an Amazon or GOG game that is not installed and was not opened before. Set the date right and press Retry | "... the store's security certificate was rejected. Check that this computer's date and time are right.", one such line in `gamelib.log`; Retry shows the sizes | – | pass | – | click | dm2 |
| I12 | Open the page of an installed Amazon game whose details are not in `store_cache/nile_install_info.json` (kept 6 hours) and press Uninstall at once, on a build with `5e1b36f4e5` | It is uninstalled, no "Uninstall failed" | – | pass | – | auto | hxn |
| I13 | Open the page of an installed GOG game whose details are not in `store_cache/gog_install_info.json` (kept 6 hours) and press Uninstall at once, on a build with `47b6600306` | It is uninstalled, no "Uninstall failed" | – | pass | – | auto | sl3 |

I8 to I10 keep their results in `100-HUMAN-UAT.md`. Phase 100 has open gaps, so run them after its fixes.

## At the next release

| # | Do | Expect | Who | From |
|---|---|---|---|---|
| R1 | Look at the draft's files, publish, let `promote-updater-feed` run | Three `checks-passed-<platform>.txt`, no "DO NOT PUBLISH", the feed succeeds | auto | 99 #98 |
| R2 | Mac: install it, close it, open a `gamelib://` link | The link is followed, no update box, the log says the check was skipped | click | 99 #99 |
| R3 | Linux: let the AppImage update itself, then read `/proc/<pid>/environ` of a helper right after the relaunch | No `.mount_GameLi` path of the old version | auto | en4 |

R1 and R2 keep their results in `99-UAT.md`.

## Waiting for something not at hand

| Check | Needs | From |
|---|---|---|
| A game runs inside gamescope (Linux) | A machine with gamescope | 99 #72 |
| A start from a Snap shows its warning once | A GameLib Snap package | 99 #90 |
| An EA or Ubisoft title installs its launcher after the signature check | An owned Epic game that uses one | 99 #51 |
| One Humble Activate shows the game without a Refresh | An unrevealed key; `2026-12-07-humble-single-activate-needs-manual-refresh-to-show-the-game.md` stays pending | 94-32 |

## If it happens

- A game leaves the Steam account: Refresh drops its tile and details, a chosen route keeps its entry; off a Mac, note "licence packages
  without contents" (c3h 7).
- Humble blocks the sign-in: the refused message shows; note the time and rule id (c3e 6).
- The first Humble refresh fails: "Couldn't refresh — no refresh has succeeded yet" (c3f).
- A slow but working network logs `causes=timeout` at a Steam connect: the limits are too tight (c3j).
- An uninstall takes a second longer or fails: look for "files left" in `gamelib.log` (ue7 24).

## Results

- D6, Mac, 2026-12-31: pass, by script, with LIMBO and Machinarium in both orders (spike 100, `run-2.jsonl` and `run-3.jsonl`).
- 2027-01-01, Mac, by script (spike 100, `launch-*.jsonl`), on `b1a69b7815`, no change to the app since:
  - A1, A2: pass. `apps=52 ... pics=ok`; both store logs of today with exit codes, yesterday's as `.old`, no name, id or tool output.
  - F9: pass. Each script once for Machinarium without Steam, Avernum 5 with and without Steam, and LIMBO, which crashes without Steam. None
    runs when the Steam app starts the game, by the operator's rule of 2026-12-27.
  - F10: pass with Machinarium and Avernum 5. LIMBO needs Steam: it ended after 0.5 s and GameLib offered to play it with Steam.
  - F12: empty arguments and the unclosed quote pass (macOS took the notification; GameLib writes no `notify():` line for it). The argument reached
    Avernum 5 with and without Steam and Machinarium without Steam, read from the process list; no visible effect was looked for. Machinarium
    then called Steam, which asked about it.
  - E16: pass, with the setting on for the run (`uninstall-*.jsonl`). With both running the Uninstall button was off, and the call behind it was refused
    with the notice. With both closed the button and the box removed LIMBO: Steam logged "finished uninstall (No Error)". `uninstall-remove.jsonl`
    says fail only because the script wanted the folder gone too; Steam leaves `.DS_Store` and its own `installscript.vdf`. After the refusal
    GameLib showed Play while LIMBO ran: a minor todo of 2027-01-01.

Windows, 2027-01-01, by script (spike 100, `startup-windows.jsonl` and `d6-windows-*.jsonl`), on `77e287b0a5`:

- A1: pass with Steam closed: the logon, then `apps=44 stale=4 unknown=0 pics=ok`. With Steam running the same `pics=ok` came without a logon,
  so nothing had been read. The Mac record does not say whether Steam was closed.
- A2: pass, on two starts. Every command has its exit code.
- E5: pass (`uninstall-windows-closed.jsonl`, `uninstall-windows-listed.jsonl`) with Avernum 5, through the button and the box, settings erased as the box
  has ticked. Folder and manifest were gone 1.5 s after Yes, nothing else in the library changed, `shadercache` stayed and Steam stayed closed. Started
  again, Steam answers "install state: uninstalled" and GameLib offers Install. Steam's registry keeps `Installed` at 1, as it does for nine older
  games. The box's final text with Steam closed is in the E12 files.
- D1: pass, after a fix (`quit-move-windows-quit-fixed.jsonl`, `-finish-back`) with Alan Wake from GOG, 9 GB, between C: and D:. Quit from the tray, No: the copy went on.
  Quit with the window's X, Yes: closed in 540 ms with the copy, and the game was whole in its old folder. After a new start "Finish move" finished it.
  Before the fix Windows also showed "Error Moving the Game" for the move the user had stopped (`-quit`, and `-fix-1-incomplete` after a first try). In
  that second run "No: the move goes on" failed by the script's own measure. `quit-move-windows-finish.jsonl` says fail only because the script wanted every file the same: after a move GameLib runs GOG's setup again, which writes
  its uninstaller and the shortcut. 455 of the 457 files in GOG's own hash list matched, all but those two. The folder picker was not used.
- D2: pass (`quit-uninstall-windows.jsonl`, `-steam`), first with Alan Wake from GOG. Quit from the tray and with the window's X, 0.9 s and 1.3 s after the Yes to
  the uninstall: both boxes said "A game is being uninstalled. Quitting GameLib can stop it partway and leave files behind. Quit anyway?" After No twice
  GameLib stayed and the game was gone after 81 s, which includes any wait for Windows' permission question. Both quits came before GOG's uninstaller
  had started. Then with Avernum 5 and Steam closed: one quit with the X, 0.3 s after the Yes, got the same box, and after No GameLib deleted the game.
  Steam, started again, does not list it. Not tried: answering Yes.
- D4: pass (`quit-game-windows.jsonl`) with Balrum from GOG, run twice. The link started it in 4.5 s. Quit with the X: "Balrum is running. Quitting
  GameLib closes it. Quit anyway?" After Yes GameLib and the game closed in 0.7 s, with no other box and no line of a failed link launch. The link was
  given to the test build as Windows gives it, as the argument of a second start; Windows' own setting opens the installed GameLib.
- G6 on Windows: pass (`wrong-folder-windows.jsonl`) with Balrum from GOG, moved by hand from `Games\GameLib` to `Games`, through the real folder picker.
  `Games` itself was refused ("Couldn't set the install folder", `not-the-game-folder` in the log, old path kept). Its own folder was taken, was still
  there after a restart, and the game started from it. Put back the same way; GameLib's record of it is as before.
- B1 and B2, GOG: pass but for a language and a DLC (`disk-full-windows-gog-setup.jsonl`, `disk-full-windows-gog-version.jsonl`), with an 8 GB test disk
  that a script filled after a third of the game. Empire Earth Gold needs DirectX: its setup and the permission question came only after Retry. Endless Sky
  was pinned to 0.11.4, and Retry kept that. Both: the message names the full disk, "(Failed)" with Retry and Remove, files kept, Verify clean after Retry.
  Left: a language and a DLC; of this account's GOG games only Alan Wake has languages, and no small one offers a DLC. Also seen: Windows' permission
  question closes by itself after 2 minutes, and GameLib then says that it "was declined". Try again worked, and the install ended as finished.
- B3: pass but for a DLC (`disk-full-windows-epic.jsonl`) with Trash Goblin, 5.5 GB, which has none, on the same test disk. No setup or permission question came
  after the failure or the retry. The script's retry run reads as a fail: it looked 3 s after the end, and GameLib gives an Epic game as installed only once its
  library is read again, 6 s here. Verify was clean. Seen in legendary 0.21.0: it goes on downloading after the disk is full (3 minutes here), and it deletes its
  list of finished files at the end of a failed run too (`manager.py`), so Retry downloaded all 1.8 GB again although 1.9 GB of files were kept.
- B4: pass (`disk-full-windows-amazon.jsonl`) with Squirrel with a Gun, 3.3 GB, on the same test disk. No setup or permission question after the failure; Retry went on
  at 34 %, and the game's three setup programs ran only after it. Verify was clean, and all 200 files were the same as in the copy from before. Two script runs in
  that file read as fails for the script's own mistakes; the notes in it say which. Found: an uninstall 3 s after opening the game's page failed ("the store
  uninstall did not answer", `uninstall-windows-amazon-early.jsonl`) and worked 15 s later. Most likely nile's read of the game's details, registered under the
  game's own id, makes GameLib refuse the uninstall as already running; the log does not keep the reason.
  Todo `2027-01-01-amazon-uninstall-is-refused-while-its-page-loads.md`.
- C1 and C3: pass (`queue-windows-resume.jsonl`) with Racine and Warbreeds (GOG). Racine paused at 3 %: Warbreeds started, Racine read "(Paused)" with Resume; Resume
  waited until Warbreeds had ended, and Racine then ran to the end in 2 minutes, so there is no `install.log` to keep. Verify was clean for both. The resumed run
  wrote Racine from its start again, the known limit of gogdl.
- C2: pass (`queue-windows-remove.jsonl`) with the same games: "Stop & Keep Files" kept the 40 MB as they were, "Delete Files" removed the folder; the other
  paused download and the other games' folders did not change.
- H1: pass (`verify-windows-epic.jsonl`) with Our Free World Demo: intact, "All files verified"; one byte of its one file changed, "Repaired 1 damaged file", also
  after leaving the page. The file was the same as before each time. `legendary.log` has the command and how it ended, `repair.log` the output.
- H3: pass (`verify-windows-epic-busy.jsonl`) with the same demo while Trash Goblin downloaded: "Another task for this game or store is still running. Try Verify
  again when it has finished." The download went on, and the same Verify worked after it was cancelled.
- G3: pass, 2027-01-02 (`verify-windows-balrum.jsonl`). Opened while Balrum ran, its page stayed for 20 s. Both new shortcuts name `goggame-1769415595.ico` and show Balrum's
  icon. Bloody Hell was not installed, so its shortcut is blank and "keeps its own icon" was not seen.
- G4: pass, 2027-01-02, with Balrum: the operator could read the notification, 3 s before the question (08:58:45 and 08:58:48). Show more details names `powershell.exe`. Both
  shortcuts went, the saves stayed (`/KEEPSAVES`), which the script calls `pass: false` because the folder is still there. Not tried: removing a DLC, the same single step.
- A4: pass, 2027-01-02, seen by the operator: names only in Settings and on the sign-in screen.
- A13: pass, 2027-01-02, after GOG's store page (Epic's is not shown inside GameLib on Windows), with `exitToTray` turned on for it. Closed with the X, the window went to the
  tray and came back each time: Show 14 s later, the icon, About, and a second start, which ended itself at once. The times are those of the operator's clicks; a log of
  the window's state agrees. Once a store page has been open, the driver (`dev_drive.rs`, `get_webview_window`) gets no answer from the page any more, so start afresh after one.
- H11: pass, 2027-01-02 (`verify-windows-gog-after-setup.jsonl`), with the published gogdl `1.4.1-gamelib.2` and Alan Wake, 459 files. The first Verify after the install said "All files
  verified"; `unins000.dat`, `unins000.exe` and `Launch Alan Wake.lnk` were the same before and after, and `unins000.dat` and the shortcut name the game's folder. Uninstalled afterwards, nothing left.
- I13: pass, 2027-01-02 (`uninstall-windows-gog-page-loading.jsonl`), with Warbreeds, installed for it and its saved details taken out. Uninstall was confirmed 0.24 s after the page opened and ran from
  20:51:13; the details came in at 20:51:15. No "Uninstall failed"; the empty `DATA/Saves` folder stays, as a save folder does.
- C11: pass, 2027-01-02 (`resume-file-windows-gog.jsonl`), with Alan Wake, whose biggest file has 3050 MB. Paused with 300 MiB of it written: "Going on inside 1 half-written file(s), 270.00 MiB are
  there already", 23 % after 22 %. GameLib quit with 1520 MiB written: it went on at 1490 MiB, 36 % after 34 %. The first Verify said "Repaired 2 damaged files", the second "All files verified". The two
  are not the download's: GOG's setup rewrites `unins000.dat` and `Launch Alan Wake.lnk`, and Verify puts back the ones GOG shipped, which name folders of GOG's own PC. So the first Verify of such a
  game says damaged when nothing is. The uninstall after it still left nothing behind (folder, Start menu, registry). Todo `2027-01-02-gog-verify-undoes-what-the-setup-changed.md`.
- C10: pass, 2027-01-02 (`resume-file-windows-epic.jsonl`), with Trash Goblin 1.6.5 instead of SOMA. Paused at 302 MB of a 659 MB file: "Going on inside 1 half-written file(s), 278.14 MiB are
  there already", and the download size went from 1802 to 1517 MiB. GameLib quit at 692 MB of a 1478 MB file (the script answered its question, but lost the text). After the start the download waits as "Paused", and Resume
  went on at 658.85 MiB, 38 % where it had been 39 %. Verify is clean, and all 659 files have the checksums they had before the uninstall.
- F21: pass, 2027-01-02 (`launch-windows-asked-by-steam.jsonl`), with Oppidum. The note comes with an argument, goes without one, and is not there with Launch without Steam off. Steam on
  Windows does ask: the game ended 3 s after its start and called Steam, and Steam waited for an answer (`ShowGameArgs`), seen by the operator. Allowed, the game started with the
  argument, and GameLib turned the setting off with its notice. Steam asked again at the next Play, which went through Steam.
- H10: pass, 2027-01-02 (`verify-windows-amazon-says-space.jsonl`), with Squirrel with a Gun on the 8 GB test disk. With 1 GB free, the notice and the notification say "The store needs
  3.33 GiB free, the size of the whole game.", and the Version row "Verify failed. There is not enough free disk space." with Retry. With 3410 MiB free (3.33 GiB), "Repaired 1 damaged file".
- A16: pass, 2027-01-02 (`gog-presence-windows.jsonl`), open and signed in from 17:07 to 18:24. 16 presence reports, one every 5 minutes, and no 401. The token was renewed at 18:07:26, just
  as a report was due, and that report went out a second later.
- I12: pass, 2027-01-02 (`uninstall-windows-amazon-page-loading.jsonl`), with Squirrel with a Gun. GameLib read its details from 18:25:42 to 18:25:45, and the uninstall ran and ended within
  that time, without "Uninstall failed". A first run proved nothing: the details came from the cache, which a library refresh does not clear. So the saved entry was taken out first.
- F15: failed, fixed and passed, 2027-01-02 (`launch-windows-other-account.jsonl`), with WazHack and Steam on the operator's second account. Steam refused at once (`AppError_5`), and after 90 s the plain
  "WazHack doesn't seem to have started" came, not the different-account notice. Cause: `loginusers.vdf` no longer has `MostRecent`; the current account has `AutoLogin` "1". With
  two accounts `read_loginusers_current_id64` then answers none. No account name or id was in `gamelib.log`.
  Fixed the same day: `AutoLogin` counts when no user has `MostRecent`, unless another user signed in later. Run again: "... Steam is signed in to a different account than
  GameLib. Switch accounts in Steam, then press Play again." Not looked at: whether Mac Steam dropped `MostRecent` too. The bridge's save sync uses the same reader there.
- E8: pass, 2027-01-02 (`uninstall-windows-login-screen.jsonl`), with Avernum 6. Steam did nothing at its login screen, and the notice came 2 minutes after the accept: "Steam didn't
  uninstall Avernum 6. If you cancelled, nothing was changed. Otherwise, make sure Steam is signed in, then try again." Steam keeps the request: about 50 s later, after the
  operator had signed in, it asked, and uninstalled the game. GameLib showed that 11 s later, when its window got the focus; the game's settings file stays, as with any late
  accept (E4).
- F2: pass, 2027-01-02 (`launch-windows-administrator.jsonl`). No installed Steam game needs administrator rights, so the operator ticked "Run this program as an administrator" for
  `WazHack.exe`; Launch without Steam was on. GameLib logged "the game needs administrator rights" and used Steam, which started the game, with no error in GameLib. It cannot
  see the folder of such a process, so Playing came 20 s after Play, from what Steam reports as running; it ended 3 s after the game did.
- F13: pass, 2027-01-02 (`launch-windows-updating.jsonl`), with ATOM RPG and Steam limited to 4000 Kbps. "Steam is updating ATOM RPG" came 90 s after Play, while Steam was still
  preparing the update (`StateFlags` 6, all byte counts 0, Steam at 0% for two minutes), and again 90 s after a second Play with the update paused (`StateFlags` 1030,
  6500048 of 618662720 bytes downloaded). The notice says the same while paused, so it does not tell the player to resume the update.
  This is also the first live check of `bebcd66efe`, the fix for the notice while Steam prepares an update.
- E13: pass, 2027-01-02 (`uninstall-windows-77gb.jsonl`), with VEIN Demo, 77 GB in 265 files. Steam was done about 2 s after the accept, and no notice came in the 2.5 minutes after it.
  So a slow removal, with very many files, is still not seen. Steam left the saves, which the game keeps in its own folder.
- F8: pass, 2027-01-02 (`needs-steam-windows.jsonl`). With Steam closed, WazHack ended 5776 ms after its start, and about 11 s later the offer to play with Steam was there; the operator pressed
  it, Steam and the game started and the setting went off. With Steam open, Oppidum ended after 2989 ms and Steam started it again: the notice with Undo came 12.6 s
  after Play and the setting went off. Hoard ran without Steam. Schedule I: Free Sample has the switch, but GameLib found no launch binary for it and played it through
  Steam, which only the log says; the setting stayed on.
- I11: pass, 2027-01-02 (`wrong-date-windows.jsonl`), with Hero of the Kingdom: The Lost Tales 3 from GOG. The date was set a year back, not ahead: that refuses the certificate
  too (`Expired` in GameLib's own check), and browsers keep their cookies. The operator read the sentence about the certificate and the date; the log has the one line. The
  first Retries, with the date right, gave the general sentence: the network was down by then (operator; GOG presence failed in the same second). With the network back the
  sizes came. For four minutes of that outage the check every 15 s still said online, by `dns-ok`, probably from the DNS cache (not looked into).
- I4: pass, 2027-01-02, seen by the operator with Trash Goblin 1.6.5, installed for it: Shift+F3 opened the Epic overlay. The game had loaded `EOSOVH-Win64-Shipping.dll`
  from GameLib's own `tools/eos_overlay` (1.3.8), and no program of Epic's launcher ran. Turning the overlay off was not tried.
- I5: pass, 2027-01-02 (`amazon-windows.jsonl`), with Squirrel with a Gun: played (seen by the operator) and stopped, uninstalled in 2 s, and installed again, 3.3 GB in
  about 10 minutes with a percent, time and speed that followed the files on disk. All 200 files had their old sizes. Its setup programs (Visual C++ twice, DirectX)
  ended with 0 after the permission prompts. Every run of nile whose end was logged gave exit code 0, with no error in `nile.log`. First run in the app of `6974137975` (helpers without PowerShell).
- A6: pass, 2027-01-02, clicked by the operator: signed out of Humble and in again with the second factor, no refused message; `gamelib.log` has `cleared 19 humblebundle.com
  cookie(s)` and then `humble:healthy`. The load of the library after it timed out at page 4, as in the todo `2026-12-25-humble-sync-times-out-at-page-4-on-windows.md`.
- C9: pass but for the percent, 2027-01-02 (`client-update-windows.jsonl`), with an update of The Ascent that was waiting in Steam, so no beta branch was needed. The row came 2 s
  after `update started`, went 14 s after a pause and 5 s after the pause that quitting Steam brought, came back 2 s after each new start, and went with the end, as did the
  Update button on the game's page. The percent was wrong: ahead of Steam, then behind, at 9 % for over four minutes, and 21 % at the end. Todo
  `2027-01-02-the-percent-of-a-steam-update-row-is-wrong-show-a-moving-bar.md`. Since `3be3b1f998` the row has a moving bar and
  no number, so the comparison that was open on the Mac is gone too.
- E10: pass, 2027-01-02 (`uninstall-windows-setting-off.jsonl`), with Avernum 6. The (i) reads as planned. With the setting off and Steam closed, Steam started and asked; cancelled
  there, the game stayed, and the notice came 2 min 1 s after Yes.
- F11: pass, 2027-01-02 (`launch-windows-arguments.jsonl`), with Avernum 6 and `-gamelib-check "two words"`, clicked by the operator. Steam asked at each of five starts. Allowed
  at once: the game got both arguments, the one with the space whole, and GameLib showed Playing. Left open: after 90 s GameLib went back to Play Now with
  "... doesn't seem to have started. Check Steam for a message ..."; allowed 103 s after Play, the game got the arguments and GameLib showed Playing. Refused: the same
  notice after 90 s, and Launching until then.
- E1, E2, E3, E4, E7, E11: pass, 2027-01-02 (`uninstall-windows-clicked.jsonl`), with Avernum 5, installed by Steam each time; the operator clicked, a script wrote down what changed.
  E1, E2: the badge went 1 to 2 s after the folder and the manifest, and the settings file went too. E3: the notice came 2 min 1 s after Yes; game and settings stayed.
  E4: accepted in Steam 3 min after Yes, the badge went with the click into GameLib. The settings file stayed, though the box had erasing ticked: GameLib had
  stopped waiting by then. E7: opened with Steam closed, the box said that GameLib deletes the files; accepted with Steam running, Steam asked as well. E11: done in E2,
  a double-click on Uninstall in the card's menu and on Yes; one box and one request in Steam's log. For a moment after it opens, the box reads `uninstall ""`, without the
  name, in three of five cases. The saves, outside the game's folder, were the same as their copy.
- A5: pass, 2027-01-02, seen by the operator: one Epic tile, signed out and in again. The list of installed Epic games is unchanged.
- A9: pass, 2027-01-02 (`verify-windows-names.jsonl`), after signing out of Amazon and in again, and then of Epic: no name, first name, id or token of either account in
  `nile.log`, `legendary.log` or `gamelib.log`, and no Windows user name in `legendary.log`. Squirrel with a Gun still shows as installed.
- A14: pass, 2027-01-02, with Epic's sign-in after GOG's store page, seen by the operator: over the main window, which was in front again the moment it was closed. A log of the
  windows agrees, but each time the sign-in window opened it also shows 2 to 3 s (once 1 s later) in which neither window of GameLib had the focus. Cause not looked into.
- G8: pass, 2027-01-02, with Balrum at 900 x 600, the smallest window: Verify and Update, then Change version…, then What's new below each other, none cut off or overlapping.
- G1: pass, 2027-01-02 (`verify-windows-declined.jsonl`), with Balrum. The operator could read the notification, 3 s before the question (09:01:33 and 09:01:36). Declined, a
  box says so and offers Try again and Cancel. Try again asked in the same second (09:33:21) and Windows got no second notification; the operator was not sure of that one.
  Focus Assist was on when asked about, and read as off before the first question.
- G2: pass, 2027-01-02, same record. The box stayed open for 11 minutes: `Stall watchdog paused`, then `re-armed … after 696s`, nothing tripped or stalled, one "Installation
  Finished" and no failure. Trash Goblin, queued behind, started only after that, and was cancelled. Declining took four tries: a Yes window right before it invites a Yes.
- C4: the second half passes, 2027-01-02 (`verify-windows-redist.jsonl`), with Empire Earth Gold (GOG, needs DirectX) and Trash Goblin (Epic). "Galaxy Common
  Redistributables" was queued once, ahead of Empire Earth. Paused, with Trash Goblin paused too, nothing ran; Trash Goblin resumed from behind and ran, and Empire Earth
  waited. Resumed, the redistributables waited for Trash Goblin, and Empire Earth for them; both were installed. The `pass: false` in the record is the script, which
  expected a fully paused queue to be called "idle" and not "paused"; it is corrected, not run again. The first half cannot be done with this library: no two of its GOG
  games need the same redistributables.
- I6: pass, 2027-01-02, with PowerShell 7.7.1: the production check reads Microsoft Corporation as the signer of `pwsh.exe`, and a copy with one byte changed is `unsigned`.
  winget now installs PowerShell as an MSIX under `C:\Program Files\WindowsApps`, not at the `C:\Program Files\PowerShell\7\pwsh.exe` that the test names, and without that
  file the test passes without checking anything. So it ran in a throwaway checkout whose only change was to take the path from a variable and fail if the file is missing.
  The test now asks `pwsh` for its own path and fails without it; it passes that way too.
- G5: pass (`verify-windows-comet.jsonl`) with Balrum: Comet started and ended with the game, `<redacted>` follows all four of its flags, and no token, id or name of the
  account is in `gamelib.log`, `comet.log`, `gog.log` or the game's `launch.log`.
- I1: pass (`verify-windows-saves.jsonl`) with Trash Goblin and "Download", which uploads nothing. Its cloud held no saves, so no file was brought over. The `pass: false`
  in the record is the script's own extra check, which took Epic's template `{AppData}/../LocalLow/…` for a real folder; it is corrected, not run again.
  Seen once, not reproduced in 6 tries: the install window kept "path might not be writable" for a good folder, set while the last one was on a drive that is gone.
  A late answer about the old folder could replace the new one's: the window does not drop it (`DownloadDialog/index.tsx`, `getSpace`).
- A15: pass (`verify-windows-signed-in.jsonl`), open and signed in from 20:40 to 22:53 with a presence report every 5 minutes. No block of 401s, but two single ones,
  at 21:45:25 and 22:50:25, each as the token ended; the report after the first one went through, GameLib was closed before the one after the second. This is the
  limit that 261227-hqf accepted, but it is not rare: a token is renewed by a report and ends 3600 s later, just as the 12th report after it is sent, so about
  every 65 minutes one report is refused. The run's own verdict is "fail" because the script then refused any 401; it now refuses two in a row.
- G7: pass (`verify-windows-version.jsonl`) with Racine: 1.0.7 installed, pinned to 1.0.5, still pinned with no update on offer after a restart and a refresh,
  Modify… showed Language and DLC only and kept the version, unpinning brought 1.0.7 back. A change of language in Modify… was not tried. Each of the two
  changes of version asked Windows' permission once.
- H2, Amazon: the damaged file passed (`verify-windows-amazon.jsonl`) with Squirrel with a Gun: "Repaired 1 damaged file", 23 MB written, all 200 files as before.
  The message gives the count, not the "Finished Repairing" of the row.
- H2, Amazon with too little space: pass, 2027-01-02 (`verify-windows-amazon-full.jsonl`). Squirrel with a Gun was moved to the 8 GB test disk with GameLib's own Move (6 s, no
  setup) and the disk was filled up. Verify said "Verify failed. Details are in the log." with Retry beside it, and the log gives "there is not enough free disk space".
  The game stayed installed. With space again, "Repaired 1 damaged file". Moved back, all 200 files are as before. nile asks for the size of the whole game, not of what is
  damaged: with 1 GB free it refused a 24 MB file as well. The user is not told that, or that space is the cause, outside the log.
- H6: pass (`verify-windows-front.jsonl`) with Our Free World Demo. GameLib in front: the message in the app and no notification. Another window in front: one
  notification with the same words.
- H2, GOG: pass with gogdl 1.4.1 (`verify-windows-gog-fixed.jsonl`) with Balrum: intact, "All files verified"; one damaged file, "Repaired 1 damaged
  file"; the folder was the same as its copy after each. Before, with gogdl 1.3.0, it failed (`verify-windows-gog.jsonl`), one byte of `glfw.dll` changed. The file was repaired, but GameLib told "Repaired 160 damaged
  files": Verify had replaced the 64-bit game with its 32-bit files. Verify again with nothing damaged "repaired" 158 files, back to 64-bit but for two.
  gogdl v1.3.0 mixes the two sets that GOG has for this game: completed todo `2027-01-01-gog-verify-swaps-32-and-64-bit-files.md`. The folder was put back from a
  copy and compared. Where gogdl gives a count, GameLib tells it in place of "Finished Repairing". Amazon was not run.
- E9: pass (`uninstall-windows-unadopted.jsonl`) with Avernum 5, installed by GameLib while Steam ran. Steam said "uninstalled" before and after, so it
  never picked the game up. GameLib asked in its own box and deleted it in 1.5 s; Steam's log has no uninstall request. The box asks only "Do you want
  to uninstall ...?" and does not say that GameLib deletes the files, as planned (row 2 of the table in 261228-ue7-01-PLAN).
- E12: pass, after a fix of the log (`uninstall-windows-locked-1.jsonl`, `-2`, `-3-fixed`), three times with Avernum 5, installed by GameLib just before and not yet picked
  up by Steam. With a file locked it failed 2.5 s after Yes, after two tries, with the notice "Couldn't finish uninstalling ...", and stayed listed. Freed,
  it was removed in 1.5 s. Before the fix the log named the locked file only by luck, among the 20 newest of over
  1,000 files left; now it names it first, with Windows' error code. The notice stayed on the page after the game was gone, because it hides itself only while GameLib is in front.
- E6: pass (`uninstall-windows-running.jsonl`) with Avernum 6, started from Steam. GameLib saw it as playing, so its Uninstall button was off; the
  call behind the button was refused with the notice, and Steam's log has no uninstall request. Afterwards GameLib showed Play while the game ran,
  as on the Mac (todo of 2027-01-01).
- F1: pass (`launch-windows-closed.jsonl`) with Avernum 6. Steam stayed closed and wrote nothing to its log. The setting was turned on by script, and
  the quit in the game was a close request to its window.
- F7: pass (`steam-card-windows.jsonl`). The switch is off, with "Not available: this game uses Steam DRM ..." behind the (i), for the six installed
  games GameLib finds DRM in, such as Raft. It is on offer for Portal, Avernum 6 and ENDLESS Space 2. No empty Steam card.
- F16: pass (`last-played-windows.jsonl`) with Avernum 6, played for a little over a minute through Steam. "46 minutes ago" became "this minute" 6 s
  after the end, and the play time went from 654 to 656 minutes. Steam's `LastPlayed` was 1 s off the clock: true UTC, not the local time seen earlier.
- F9: pass (`launch-windows-direct.jsonl`, `launch-windows-steam.jsonl`). Each script once for Avernum 6 and Avernum 5 without Steam, none when Steam starts Avernum 6.
- D6: pass with Avernum 6, then Avernum 5, counted by `powercfg /requests`. In the other order Avernum 5 crashed by itself.

Windows, 2026-12-31: A3 and A12 passed, evidence in the wfx and art files. I3 was not run: the operator waived it on a stub-game
test (quick 261231-dze), see the 99 A7 file.

The Mac cells include the GOG, Epic and Amazon results of 2026-12-31 up to `4f6cf1709b`; their evidence is in the
8i2 file. H5 is left to the tests, by the same record. Earlier results are in the source files.

## Sources

Todos are in `.planning/todos/completed/`, summaries in `.planning/quick/<id>-*/`.

| Key | Source |
|---|---|
| hqe, hqf, hqg, hqh | Summaries 261227-hqe to 261227-hqh; todo `2026-12-27-live-checks-of-batch-261227-hqd.md` |
| hoe | Summary 270102-hoe |
| hxn | Summary 270102-hxn |
| idd | Summary 270102-idd |
| i7p | Summary 270102-i7p |
| sl3 | Summary 270102-sl3 |
| c3e to c3k, fx4 | Summaries 261229-c3e to 261229-c3k and 261229-fx4; todo `2026-12-29-live-checks-of-batch-261229-c3d.md` |
| 8i2 | `2026-12-28-live-checks-of-failed-installs-and-updates.md` |
| ue7 | `2026-12-29-live-checks-of-the-steam-uninstall-fixes.md` |
| vij | `2026-12-29-live-checks-of-launch-without-steam-on-windows-and-linux.md` |
| vqa | `2026-12-30-live-check-of-launch-arguments-for-steam-games.md` |
| gjo | `2026-12-31-live-checks-of-steam-update-rows.md` |
| scz | `2026-12-30-live-check-of-quick-261230-scz.md` |
| r7h | `2026-12-30-bridge-launches-a-game-whose-scan-found-missing-steam-functions.md` |
| vmk | `2026-12-30-disable-nvapi64-for-every-godot-opengl-game-under-crossover.md` |
| tdo | `2026-12-30-live-checks-of-batch-261230-tdo.md` |
| art | `2026-12-04-offline-cover-art-live-check.md` |
| uac | `2026-12-05-gog-setup-permission-notice-lead-live-check.md` |
| wfx | `2026-12-25-store-helpers-flash-console-windows-on-windows.md` |
| en4 | `2026-12-27-relaunch-after-linux-self-update-keeps-the-old-appimage-environment.md` |
| cdj, eq7, f25, g7a | Summaries 261231-cdj, 261231-eq7, 261231-f25, 261231-g7a; no todo held cdj, eq7 and f25's cancel check |
| dm2 | Summary 261231-dm2 |
| fij | Summary 270102-fij |
| iwh | Summary 270102-iwh |
| 99 | `99-UAT.md`; todos `2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-windows.md` (A7) and `-on-linux.md`, `2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md` and `-linux-`, `2026-12-11-live-check-move-over-a-folder-holding-another-stores-install.md`, `2026-12-27-live-checks-of-the-phase-99-update-fixes-before-the-next-release.md` |
| 100 | `.planning/phases/100-game-page-without-the-menu/100-HUMAN-UAT.md` |
