---
status: pending
phase: 99-sidecar-deletion
source:
  [
    99-CONTEXT.md,
    99-RESEARCH.md,
    88-VALIDATION.md,
    91.2-CONTEXT.md,
    94-VALIDATION.md,
    2026-12-17-phase-99-finished-list-survives-an-upgrade.md,
    2026-12-11-live-check-move-over-a-folder-holding-another-stores-install.md,
    2026-12-19-library-empty-after-sign-in-reproduce-on-signed-build.md
  ]
started: 2026-12-23T00:00:00Z
updated: 2026-12-27T00:00:00Z
---

## How this gate runs

This is the one live checklist for Phase 99. There is one sitting for each operating system: macOS (M), Windows (W) and
Linux (L). Each machine is visited for the same four steps, in this order:

1. Version 0.15.6 (the last one with the sidecar) is installed from its draft release, signed in, and its state is noted.
2. The 0.16.0 draft is installed over it.
3. The other checks run on that same 0.16.0.
4. After 0.16.0 and 0.16.1 are both published, 0.16.0 updates itself to 0.16.1.

The five items whose heading starts with "Update to 0.16.1" are step 4. In the draft sitting, skip over them and run every
other item of the sitting, in the order written.

**Who does what.** You click, install and say what you see. Claude asks for one step at a time, says what should happen,
runs the commands, reads the log and writes the result down. Claude says "human required" out loud before it waits for you.

**Which rule an item has.**

- `must pass`: the update test and the packaging checks. A failure stops the phase until it is fixed.
- `triage`: a failure becomes a todo that is accepted as an open gap, unless it loses data or stops a game or GameLib from
  starting. Then it is treated as `must pass`.
- `if to hand`: the check needs something you may not have (a tool, a title, an account). Without it, it is recorded as
  `skipped — not run: needs <what>`, a todo keeps it, and the phase goes on.
- `extra`: not part of this phase's decisions. It runs only if you said yes to it.

**Rules that always apply.**

- Every step that closes GameLib ends "then reply done". Close GameLib the normal way (Cmd+Q on the Mac, the window or tray
  menu elsewhere) unless the step says otherwise.
- If a step needs the network off, turn it off only for the action being tested and turn it back on before you reply.
- Use only disposable games, ones you choose and do not mind moving or uninstalling. Touch no other installed game.
- Never reveal or redeem a Humble key in this gate, above all not the two test games bought on 2026-12-03. Humble checks
  are sync only, reveal nothing.
- Nothing secret goes into this file: no token, no account name, no e-mail address. Paste only command names, exit codes and
  log lines with such parts removed.
- A problem is written down and the sitting carries on. Nothing is repaired during a sitting.

**The log.** Each start of GameLib begins a new `gamelib.log` and renames the old one, so Claude copies it after each close.
Where it is: macOS `~/Library/Logs/GameLib/gamelib.log`; Windows `%LOCALAPPDATA%\GameLib\logs\gamelib.log`; Linux
`~/.local/state/GameLib/logs/gamelib.log`.

**The way back.** Before the first start of 0.16.0 on a machine, with GameLib closed, the whole data folder is copied into a
private gate directory on that machine: macOS `~/Library/Application Support/GameLib` (an older folder shows as `gamelib`; the
Mac treats both as one name); Windows `%APPDATA%\GameLib`; Linux `~/.config/GameLib`, with the capital letters, or under
`$XDG_CONFIG_HOME` if that is set. On the Mac Claude makes the copy; elsewhere you do. To go back: close GameLib, install 0.15.6
again from its file and put the copied folder in place of the current one. The copy can hold sign-in data: it stays on that
machine, is never committed, and is deleted at the end of 99-22. What is in the Keychain (or the system's password store) is not in the copy.

## Sitting M: macOS

### 1. Version 0.15.6 is installed, signed in and noted

steps:

1. Download the 0.15.6 disk image from its draft release on GitHub, drag GameLib into Applications and open it.
2. Sign in to Epic, GOG, Amazon, Steam and Humble. In Settings, save your SteamGridDB and IsThereAnyDeal keys if you have
   them.
3. In Settings, set and write down these five values: Choose App Language, Select Theme, Default Installation Path,
   Maximum Number of Workers when downloading, Add desktop shortcuts automatically. Make at least two of them differ from
   what they were. Leave "Check for GameLib Updates on Startup" on.
4. Have one installed game from each of Epic, GOG, Amazon and Steam.
5. Have at least two finished downloads under Completed in the Download Manager, and one download that waits: an Epic, GOG
   or Amazon download you paused by hand, or a Steam download. Any other download goes on by itself at the next start.
6. Tell Claude the Completed entries and the waiting entry. Claude writes the noted list down.
7. Close GameLib with Cmd+Q, then reply done.

expected: 0.15.6 starts with every store signed in, and the signed-in stores, the five setting values, the Completed list, the waiting download and one installed game per store are all written down before GameLib is closed.
result: pass — 0.15.6 was the installed app, file for file the release. Epic, GOG, Amazon and Steam signed in; the five values noted (Spanish, GameLib Light, default path, 0 workers, desktop shortcuts on), 61 finished entries, one hand-paused GOG download, an installed game per store. Humble was not: its session had expired (`humble:expired` in the log) and its login page answered 403 "Request blocked" that evening. **Third 0.16.0 draft (`d89a33d213`, 2026-12-25): the first GOG sign-in passes.** With `gog_store` moved away GameLib started signed out of GOG and signed in to the other four; the operator signed in, the log says `Login Successful` and `gog:healthy humble:healthy legendary:healthy nile:healthy steam:healthy`, 10 GOG games were read, and the new folder is `drwx------` and holds `auth.json`. The same step on the first 0.16.0 draft, started by mistake just before, failed with `Process exited with code 1`, `stdoutLength: 0`, so macOS had the fault too.
rule: must pass
source: 99-CONTEXT.md D-01; 2026-12-17-phase-99-finished-list-survives-an-upgrade.md

### 2. Install the 0.16.0 draft over 0.15.6

steps:

1. Download the 0.16.0 disk image from its draft release. Do not uninstall 0.15.6.
2. Drag GameLib into Applications, choose Replace, then open it. A box saying the app was downloaded from the internet is
   normal. Watch this first start for a box asking for your password or the Keychain (item 3), and answer nothing on such a
   box before you have said what it says.
3. Open Settings, then System Information, and read the version.

expected: the old app is replaced without any extra step, the new one starts and shows its library, and System Information shows GameLib 0.16.0.
result: pass — the image was downloaded with Safari and has GitHub's checksum; the app was replaced and starts; the operator reports everything passes and the installed app's version is 0.16.0.
rule: must pass
source: 99-CONTEXT.md D-01

### 3. No Keychain box on the first start of 0.16.0

steps:

1. From the first start on, watch for any box that asks for your password or for access to the Keychain. If one appears, say
   what it says before you press anything.
2. Open each store's library, press Refresh, open Humble Keys and press "Sync now" (reveal nothing), and open the Settings
   page that holds the SteamGridDB and IsThereAnyDeal keys.

expected: macOS never asks for your password or for Keychain access, neither at the start nor during any of these actions.
result: pass — the operator saw no password or Keychain box at any time from the first start of 0.16.0 on, over five starts, a Humble sign-in and sync, and the page with the two API keys. The log reads the Steam and Humble entries with `outcome=found`.
rule: must pass
source: 99-CONTEXT.md D-01; 99-RESEARCH.md "Credential and settings carry-over"

### 4. Every store is still signed in

steps:

1. Look at each store's sign-in state in GameLib.
2. Refresh the libraries and press "Sync now" on Humble Keys (sync only, reveal nothing).
3. Claude reads Steam's stored user data on disk, without printing it, and compares it with what was there before the
   install. The Steam tile hides the account name on purpose, so the tile proves nothing.
4. Check that both saved API keys still read as saved.

log: a Humble sync that shows no keys and no error is a known open problem (todo about a Humble session held only in the
vault); record it as seen, with what a new Humble sign-in did.

expected: Epic, GOG, Amazon, Steam and Humble are signed in without signing in again, Steam's stored data names the same account as before, Refresh and Humble sync work, and the SteamGridDB and IsThereAnyDeal keys you saved are still saved.
result: pass — Epic, GOG, Amazon and Steam signed in without signing in again (`gog:healthy legendary:healthy nile:healthy steam:healthy`); Steam's stored account data is the same as before; both API keys show as saved. Not proven here: a live Humble session over the upgrade, because it had expired before (item 1). Humble's sign-in worked in 0.16.0 after the 403 of item 1 went away by itself, cause unknown; the sync then read 47 orders and 38 keys, and that session outlived the later restarts and the second install. Items 22 and 61 check the Humble upgrade on the other systems.
rule: must pass
source: 99-CONTEXT.md D-01; 99-RESEARCH.md "Credential and settings carry-over"

### 5. Settings and library are unchanged

steps:

1. Open Settings and compare the five values with the ones noted in item 1.
2. Look through the library and compare the installed games with the noted ones.

expected: all five settings have the noted values, every store lists its games, and the same games are marked installed.
result: pass — a comparison of every key of the settings files before and after shows no changed setting; the installed lists of Epic, GOG and Amazon are the same.
rule: must pass
source: 99-CONTEXT.md D-01

### 6. The finished list and the queue are the same

steps:

1. Open the Download Manager.
2. Compare Completed and the waiting entry with the list noted in item 1.

expected: the Completed entries and the waiting download look exactly as noted before the install.
result: pass — accepted by the operator 2026-12-27 (first scored `issue`): the 61 Completed entries are identical and the waiting GOG download is still there, but the first start of 0.16.0 resumed it although it had been paused by hand (log 22:49:40 `Installing 1207658777`). 0.15.6 does not store a pause, so 0.16.0 could not know of it. The operator paused it again, 0.16.0 stored that (`userPaused`), and it stayed paused over the next start. GOG's shared redistributables were queued as an update beside it. Nothing was lost.
rule: must pass
source: 2026-12-17-phase-99-finished-list-survives-an-upgrade.md

### 7. A running download goes on by itself after a restart

steps:

1. Start the download of a large Epic, GOG or Amazon game (not Steam) and do not pause it.
2. While it runs, close GameLib with Cmd+Q. When it asks about the download, answer Yes, then reply done.
3. Start GameLib again and touch nothing for one minute.
4. Afterwards remove the download from the queue, or let it finish, before the next item.

expected: within about half a minute, with no click at all, the download is running again from where it left off.
result: pass — GOG download of Empire Earth, quit with Cmd+Q while running (`The app is quitting; 1207658777 stays in the download queue`); after the start it ran again by itself in 6 seconds (`Attempting to continue the download`). GOG's downloader keeps finished files and starts the unfinished one again; here that is one file of over 500 MB, so the shown percentage fell back. The operator did not say whether GameLib asked before quitting; the log has 3 seconds between the quit and the exit.
rule: triage
source: 99-CONTEXT.md D-02 (item 15 can only be done if this works)

### 8. No Node and no sidecar while GameLib runs

steps:

1. With GameLib open, Claude lists the processes GameLib started.
2. Claude looks inside the installed app for a sidecar or Node program.
3. Quit GameLib from its own menu (GameLib, then Quit), then reply done. Claude lists the processes again.

log: a `gamelib-shell` child is the clean-up helper and is expected. Node programs of other tools on the Mac do not count;
only processes GameLib started do.

expected: no process started by GameLib is called `node` or `gamelib-sidecar`, and the installed app holds neither program; after quitting from the menu, no GameLib process is left.
result: pass — `gate-capture.sh probe`: no node or sidecar child under the shell; no such file in the installed app; after GameLib, Quit in the menu `exit finished in 639 ms` and no GameLib process left.
rule: must pass
source: 99-CONTEXT.md D-07; 99-RESEARCH.md live check row 1; 99-15-SUMMARY.md (menu Quit not confirmed there)

### 9. The installed app is signed, notarized and stapled

steps:

1. Claude runs, on the installed app:
   `codesign --verify --deep --strict --verbose=2 /Applications/GameLib.app`,
   `spctl --assess --type execute --verbose=4 /Applications/GameLib.app` and
   `xcrun stapler validate /Applications/GameLib.app`.

expected: all three accept the app: the signature is valid, macOS names it a notarized Developer ID app, and the stapled notarization ticket validates.
result: pass — `valid on disk`, `satisfies its Designated Requirement`; `accepted`, `source=Notarized Developer ID`; `The validate action worked!`.
rule: must pass
source: 99-RESEARCH.md live check row 1

### 96. Installing 0.16.0 a second time over itself changes nothing

steps:

1. Close GameLib with Cmd+Q, then reply done. Claude lists the settings and stored files.
2. Drag GameLib from the same 0.16.0 disk image into Applications again, choose Replace, and open it.
3. Look at the store sign-ins, the five settings and the Download Manager. Watch for a Keychain box.

expected: no Keychain box, the same stores signed in, the same five settings and the same Completed list as before the second install.
result: pass — no Keychain box; all five stores healthy; no settings key changed between the lists made before and after the second install; the 61 Completed entries are identical. Only the queue differs, because the waiting download was resumed on purpose for item 7.
rule: must pass
source: 99-20-PLAN.md (RET-02, installing twice)

### 10. A start against today's feed offers no update

steps:

1. Check that "Check for GameLib Updates on Startup" is on.
2. Close GameLib with Cmd+Q, then reply done.
3. Start it again and wait one minute.

log: `updater: up to date`.

expected: no update box appears, and GameLib's log says it is up to date.
result: pass — two starts, no box; log `updater: up to date`, 16 to 18 seconds after each start.
rule: must pass
source: 99-CONTEXT.md D-09

### 11. A move is refused when the folder holds another store's game

steps:

1. Pick a small disposable Epic game that is installed. Install a small disposable GOG game into a folder inside that Epic
   game's install folder (choose that folder as the GOG install path). If GameLib will not install there, say so and Claude
   helps to place it.
2. On the Epic game's page, open the Install tab, press "Move…" and pick an empty folder somewhere else.
3. Start both games once.

log: `Refused to move the install folder: nested-known-install`.

expected: GameLib refuses, saying the install folder holds another game's install; both games are where they were and both still start.
result: pass — Trash Goblin (Epic) with Racine (GOG) inside its folder. The move was refused with "its install folder holds another
  game's install", log `nested-known-install`; both folders and both records are where they were, and both games started.
  Found on the way: after a store sign-in no folder window opens until a restart, todo
  2026-12-25-no-file-picker-after-a-store-sign-in-on-macos.md.
rule: triage
source: 2026-12-11-live-check-move-over-a-folder-holding-another-stores-install.md

### 12. A game with an installed DLC can still be moved

steps:

1. Pick a disposable Epic game that has a DLC installed.
2. On its page, open the Install tab, press "Move…" and pick an empty folder.

expected: the move is not refused, and the game and its DLC are in the new folder and start from there.
result: skipped — not run: no installed Epic game on this Mac has a DLC (legendary's installed list holds one game, no DLC).
rule: if to hand
todo: 2026-12-23-epic-dlc-record-keeps-the-old-path-after-a-move.md
source: 2026-12-11-live-check-move-over-a-folder-holding-another-stores-install.md

### 13. Update to 0.16.1: the box appears and "Not now" changes nothing

steps:

1. 0.16.0 is installed and closed, and 0.16.1 is published. Start GameLib and wait about 15 seconds after the window is
   ready. Nothing else in the window can be used while the box is open.
2. Read the box out, then press "Not now".
3. Check the version in Settings, System Information, and look at the Download Manager.
4. Close GameLib with Cmd+Q, then reply done.

log: `updater: 0.16.1 offered`.

expected: a box says that version 0.16.1 is available, with the buttons "Not now" and "Install"; after "Not now" GameLib is still 0.16.0 and nothing was downloaded or changed.
result: pass — 2026-12-27. `(08:37:18) updater: 0.16.1 offered`, 16 s after the start; the operator read the box as an update to 0.16.1 being available and pressed "Not now". The installed app was still 0.16.0, every key of the settings files and both download lists were the same as before, and the exit was clean.
rule: must pass
source: 99-CONTEXT.md D-02, D-09

### 14. Update to 0.16.1: closing GameLib right after "Install" leaves a working app

steps:

1. Start GameLib and wait for the box.
2. Press "Install" and close GameLib at once with Cmd+Q, then reply done.
3. Start GameLib again. When the box comes, press "Not now", close GameLib with Cmd+Q, then reply done.
4. If the update was faster than you and 0.16.1 came up, that is not a failure: install 0.16.0 again from its file and try
   this item once more.

expected: the next start is a 0.16.0 that works as before, with the same stores signed in, and it offers 0.16.1 again.
result: pass — 2026-12-27. Offer at 08:40:15, Cmd+Q at 08:40:17 during the download: `WARN: updater: the download failed`, `exit finished in 417 ms`. The app on disk was still 0.16.0 with a valid signature. The next start had all five stores healthy and offered 0.16.1 again (08:40:47); settings and lists unchanged.
rule: must pass
source: 99-CONTEXT.md D-02

### 15. Update to 0.16.1: the new version is installed and running

steps:

1. Start GameLib, wait for the box and press "Not now".
2. Start the download of a large Epic, GOG or Amazon game (not Steam: a Steam download waits for you after a restart).
3. While it runs, close GameLib with Cmd+Q. When it asks about the download, answer Yes, then reply done.
4. Start GameLib again and touch nothing: the download goes on by itself, then the box comes.
5. Press "Install". GameLib first fetches the update, then asks about the running download. Answer Yes and wait.
6. Check the version, the signed-in stores (sync only on Humble, reveal nothing), the five settings, the library and the
   Download Manager. Watch for a Keychain box. Claude runs the checks of items 8 and 9 on the updated app.
7. Close GameLib with Cmd+Q (answer Yes if it asks about the download), then reply done.

log: in the order `updater: 0.16.1 offered`, the download going on before it, and the question about the download only after
the package was fetched.

expected: GameLib downloads the update, asks about the running download, and after Yes closes and comes back by itself as 0.16.1, with the same stores signed in, the same settings, library and Completed list, no Keychain box, and the game still in the download list.
result: pass — 2026-12-27, with Alan Wake (GOG) downloading. The start at 08:44:35 went on with the download by itself (`Installing 1207659037` at 08:44:41), then `(08:44:52) updater: 0.16.1 offered`, `(08:45:24) The app is quitting; 1207659037 stays in the download queue`, `exit finished in 376 ms`; 0.16.1 started by itself at 08:45:25 and logged `(08:45:42) updater: up to date`. All five stores healthy, no settings key changed, 62 finished entries as before, the game still queued and going on. The app in Applications is 0.16.1: `codesign --verify` ok, accepted, `source=Notarized Developer ID`, stapled; `noNodeInPackage` 518 files, 0 findings. The question about the download has no log line of its own; the operator answered "yes" to the list of what to look for, which also named the version, the stores and no Keychain box.
rule: must pass
source: 99-CONTEXT.md D-02, D-03; 2026-12-17-phase-99-finished-list-survives-an-upgrade.md

### 16. Update to 0.16.1: a second start shows no box

steps:

1. Start the updated GameLib and wait one minute.

log: `updater: up to date`.

expected: no update box appears and GameLib is still 0.16.1.
result: pass — 2026-12-27. The second start of 0.16.1 logged `(08:47:06) updater: up to date` and offered nothing; the operator reported no box.
rule: must pass
source: 99-CONTEXT.md D-02

### 17. Update to 0.16.1: a gamelib link opens the running copy

steps:

1. Leave the updated GameLib open.
2. Claude writes out the line `open 'gamelib://launch?appName=<installed game>&runner=<store>'` with a real game; run it.
3. If another copy of GameLib opens, say which one: the Mac may have several copies that claim these links.
4. Stop the game.

expected: the GameLib that is already open takes the link and starts the game, and no second GameLib appears.
result: pass — 2026-12-27, Endless Sky (GOG): `(08:48:04) link (OS deep link): started, cold=false`, `Launching Endless Sky (1829678475)`. One GameLib process ran, from Applications, although an old 0.11.0 copy is also on this Mac. The game was quit and GameLib closed cleanly.
rule: must pass
source: 99-CONTEXT.md D-02

### 18. Games show right after signing back in to GOG and Amazon

steps:

1. You said yes to this item on 2026-12-24, so it is part of the sitting.
2. Sign out of GOG and sign in again, then look at the library without restarting. Do the same for Amazon.

log: if games are missing, Claude reads the trace lines with the guide "How to read a failing run" in
`.planning/debug/library-empty-after-sign-in.md`, and copies the log before GameLib is started again.

expected: after each sign-in the store's games appear without restarting GameLib.
result: pass — 2026-12-25, one run without a restart. Log: GOG signed out and in, library read back signed in with 10 entries; Amazon the
  same with 3 entries.
rule: extra
source: 2026-12-19-library-empty-after-sign-in-reproduce-on-signed-build.md

## Sitting W: Windows

The Windows builds are unsigned: a SmartScreen warning ("More info", then "Run anyway") is expected and is not a failure.
If closing the window only hides GameLib, close it from the tray icon menu.

### 19. Version 0.15.6 is installed, signed in and noted

steps:

1. Download the 0.15.6 setup file from its draft release and install it.
2. Do steps 2 to 6 of item 1 here: sign in to all five stores, save the two API keys, note the five settings values, one
   installed game per store, the Completed downloads and one waiting download (paused by hand, or a Steam download).
3. Close GameLib, then reply done.

expected: 0.15.6 starts with every store signed in, and the signed-in stores, the five setting values, the Completed list, the waiting download and one installed game per store are all written down before GameLib is closed.
result: pass — 0.15.6 installed over a 0.8.0 install (Windows lists it as 0.15.6). Epic, GOG, Amazon, Steam and Humble signed in. The five values noted: English, GameLib Light (changed), default path, 0 workers, desktop shortcuts on (changed); updates on startup left on. No API key saved: neither key was to hand, so the key half of item 22 cannot be shown. Installed per store: Epic Our Free World Demo, GOG Balrum, Amazon Squirrel with a Gun and Kiborg, Steam many (Terraria among them). 32 finished entries; one hand-paused GOG download (Bloody Hell, paused 08:18:21). Data folder copied (692 files) and log kept, outside the repository. Seen on 0.15.6: each start and later actions (opening the library and others) flashed a cascade of console windows in front of GameLib for a few seconds, one per `powershell Start-Process` helper call (legendary, gogdl, nile) — for item 20 to compare on 0.16.0. **Third 0.16.0 draft (`d89a33d213`, 2026-12-25):** its setup (sha256 as in `99-RELEASE.md`) went over the second draft; with `gog_store` moved aside the first GOG sign-in passed and the library showed.
rule: must pass
source: 99-CONTEXT.md D-01; 85-CONTEXT.md D-10

### 20. Install the 0.16.0 draft over 0.15.6

steps:

1. Download the 0.16.0 setup file from its draft release. Do not uninstall 0.15.6.
2. Run it, then start GameLib and open Settings, System Information. Watch this first start for any sign-in or password box
   (item 21).

expected: the installer replaces the old version without any extra step, GameLib starts and shows its library, System Information shows 0.16.0, and Windows lists one installed GameLib.
result: pass — GameLib starts with its library, System Information shows 0.16.0, Windows lists one GameLib (0.16.0), and the only GameLib process is gamelib-shell. One extra step: the setup asked "Uninstall before installing" or "Do not uninstall"; the default (uninstall before installing) was taken and no data was lost. Seen: the cascade of console windows from item 19 still appears on 0.16.0, at start and at later actions (the store helpers legendary, gogdl and nile each show a console window) — a todo for triage in 99-21. The paused Bloody Hell download went on by itself and finished (see item 24); GOG's own setup then asked for admin rights once (`Running elevated`, the download waited about 20 s on the user).
rule: must pass
source: 99-CONTEXT.md D-01

### 21. No password or sign-in box on the first start

steps:

1. From the first start on, watch for any box that asks you to sign in or to enter a password.
2. Open each store's library, press Refresh, open Humble Keys and press "Sync now" (sync only, reveal nothing), and open the
   Settings page with the two API keys.

expected: no box asks for a password or a sign-in, neither at the start nor during any of these actions.
result: pass — no sign-in or password box at the first start, on Refresh (one press refreshes every signed-in store; four console windows flashed, see item 20), on Humble "Sync now" or on the Settings page.
rule: must pass
source: 85-CONTEXT.md D-10

### 22. Every store is still signed in

steps:

1. Look at each store's sign-in state, Refresh, and press "Sync now" on Humble Keys (sync only, reveal nothing).
2. Claude reads Steam's stored user data on disk, without printing it, and compares it with what was there before.

expected: Epic, GOG, Amazon, Steam and Humble are signed in without signing in again, Steam's stored data names the same account as before, and both saved API keys still read as saved.
result: pass — all five stayed signed in without a new sign-in (log: `sign-in outcomes: gog:healthy humble:healthy legendary:healthy nile:healthy steam:healthy`), which shows the Humble sign-in over the upgrade that item 4 could not. Steam's stored user data is unchanged against the 0.15.6 copy (compared by hash, not printed). API keys: not shown, none was saved in item 19. Seen: Humble "Sync now" ran 15+ s then toasted "Couldn't refresh your Humble library" — the log has `Humble library: page 4 failed: action failed: timeout` after pages 2 and 3 needed a fresh page; the sign-in is fine and 0.15.6 failed the same sync at 08:13:51, so not new in 0.16.0. Its banner read "Couldn't refresh - showing data from ago", with the time missing. Both are todos for triage in 99-21.
rule: must pass
source: 85-CONTEXT.md D-10; 99-CONTEXT.md D-01

### 23. Settings and library are unchanged

steps:

1. Compare the five settings values and the installed games with the ones noted in item 19.

expected: all five settings have the noted values, every store lists its games, and the same games are marked installed.
result: pass — read from the settings file: English, GameLib Light, the default path, 0 workers, desktop shortcuts on, updates on startup on, all as noted. Each store lists its games after Refresh. The same games are installed (Epic Our Free World Demo, GOG Balrum, Amazon Squirrel with a Gun and Kiborg), plus Bloody Hell, which the resumed download of item 24 finished.
rule: must pass
source: 99-CONTEXT.md D-01

### 24. The finished list and the queue are the same

steps:

1. Open the Download Manager and compare Completed and the waiting entry with the list noted in item 19.

log: known from the Mac sitting (item 6): 0.15.6 does not store that a download was paused, so the first start of 0.16.0 resumes it.
Record it as seen; pause it again and check that it stays paused over the next start.

expected: the Completed entries and the waiting download look exactly as noted before the install.
result: pass — all 32 finished entries came over, none missing. As known from item 6, the hand-paused Bloody Hell went on by itself at the first start of 0.16.0 and finished (entry 33). Pause kept over a restart on 0.16.0: Empire Earth Gold Edition (GOG) paused by hand, Trash Goblin (Epic) queued behind it; after a close and a start, untouched for a minute, Empire Earth was still paused and Trash Goblin still waiting (GameLib also queued Galaxy Common Redistributables at that start). Seen: pausing a download does not start the next one in the queue, so Trash Goblin cannot start while Empire Earth is paused — a todo for triage in 99-21.
rule: must pass
source: 2026-12-17-phase-99-finished-list-survives-an-upgrade.md; 99-CONTEXT.md D-03

### 25. A running download goes on by itself after a restart

steps:

1. Start the download of a large Epic, GOG or Amazon game (not Steam) and do not pause it.
2. While it runs, close GameLib and answer Yes to the question about the download, then reply done.
3. Start GameLib again and touch nothing for one minute. Afterwards remove the download, or let it finish.

expected: within about half a minute, with no click at all, the download is running again from where it left off.
result: pass — Trash Goblin (Epic) closed with Yes at 7.3% (`stays in the download queue`, exit finished in 505 ms); at the next start the download began again 5 s after the shell came up, with no click, from 7.17%. Seen on the way: removing the paused Empire Earth did not start Trash Goblin either (the queue finding of item 24), so it was started by hand.
rule: triage
source: 99-CONTEXT.md D-02 (the install item of this sitting can only be done if this works)

### 26. No Node and no sidecar while GameLib runs

steps:

1. With GameLib open, open Task Manager, Details tab, and look for `node.exe` and `gamelib-sidecar.exe`.
2. If there is a `node.exe`, Claude checks whether GameLib started it or another program did.

expected: GameLib has started no `node.exe` and no `gamelib-sidecar.exe`.
result: pass — with GameLib open and downloading (after item 25's restart), the process list held no `node.exe` and no `gamelib-sidecar.exe` from any parent; GameLib's only process is gamelib-shell.
rule: must pass
source: 99-CONTEXT.md D-07

### 27. No old sidecar file is left in the install folder

steps:

1. Open the folder GameLib is installed in and search it, with its subfolders, for `gamelib-sidecar.exe`.

expected: the file left over from 0.15.6 is gone: no `gamelib-sidecar.exe` anywhere in the install folder.
result: pass — `%LOCALAPPDATA%\GameLib` searched with subfolders: no `gamelib-sidecar.exe`, no `node.exe`, no `node-dist` or `binaries` folder. It holds gamelib-shell.exe, uninstall.exe, logs, the WebView2 folder and build (237 files: runner programs, fixes, locales).
rule: triage
source: 99-CONTEXT.md D-07

### 28. A start against today's feed offers no update

steps:

1. Check that "Check for GameLib Updates on Startup" is on, close GameLib, then reply done.
2. Start it again and wait one minute.

log: `updater: up to date`.

expected: no update box appears, and GameLib's log says it is up to date.
result: pass — "Check for GameLib Updates on Startup" is on (settings file); two separate starts of 0.16.0 (08:39 and 08:43) each logged `updater: up to date`, and no update box appeared at either.
rule: must pass
source: 99-CONTEXT.md D-09

### 29. A real game starts from Play, shows its status and stops

steps:

1. Press Play on an installed game that is a real title, not a test program.
2. Watch the game page while it starts and runs, then stop it with the Playing (Stop) button.

expected: the game starts, GameLib shows it as launching and then playing, and Stop closes the game and returns the button to Play.
result: issue — Balrum (GOG) started and the page showed launching, but 4 s after the launch the whole window went blank with "Error: Cannot get game info" in place of playing (log: `[Gog] stdout = false and res.abort = false in getInstallInfo`, then `[Frontend] Error: Cannot get game info`). "Refresh library" on the error page did not clear it (five more of the same error); navigating away and back restored the page. Stop then closed the game (`Killing Comet!`) and the button went back to Play. A todo for triage in 99-21: losing the whole window to an error page while a game runs.
rule: triage
todo: 2026-12-25-game-page-replaced-by-cannot-get-game-info-while-a-game-runs.md
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-windows.md; 88-VALIDATION.md handoff 1

### 30. Closing GameLib while a game runs asks first

steps:

1. Start a game, wait until it shows as playing, then close GameLib.
2. Read the question and say yes, then reply done.

expected: GameLib asks before closing and names the running game; after yes, both the game and GameLib are gone.
result: pass — Balrum started again (08:49:40, and this time no error page), the window close asked first and named Balrum; after yes the game and GameLib were both gone (`exit finished in 379 ms`, no Balrum, comet or gamelib process left).
rule: triage
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-windows.md; 88-VALIDATION.md handoff 1

### 31. Play time is recorded and the after-exit script runs

steps:

1. Start GameLib again. In the game's settings, in the Scripts card, set "After exit" to a script Claude writes out, which creates a small file.
2. Note the play time, play for about two minutes, then close the game from inside the game.
3. Look at the play time and for the file. Remove the script setting afterwards.

expected: the play time has grown by about the time you played, and the script's file exists with the time the game closed.
result: pass — Balrum, "After exit" set to a gate script that appends the time to a file. Played 08:52:46 to 08:55:32 (about 2 min 46 s), closed from inside the game. Play time went from 10 to 13 minutes; the script's file reads `after-exit ran at … 8:55:32`, the second the game closed (lastPlayed matches).
rule: triage
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-windows.md; 88-VALIDATION.md handoff 1

### 32. A running game is picked up again after GameLib is force-ended

steps:

1. Start a game and wait until it shows as playing (the after-exit script of item 31 can stay on for this).
2. In Task Manager, Details tab, end only `GameLib.exe` (End task, not End process tree). The game must keep running. Then
   reply done.
3. Start GameLib again, then close the game from inside the game.

expected: the game survives, GameLib shows it as playing again, and when it closes the play time is recorded and the after-exit script runs.
result: pass — Balrum running and shown as playing; only `gamelib-shell.exe` was ended (Stop-Process by PID, no tree), and Balrum and its two gogdl processes lived on (comet.exe ended with GameLib). Done twice, the game kept running across both. Each start logged `launch re-adoption: 1 adopted`. First start: the library tile did not show playing until the game page was opened; on the repeat, untouched on the library page, the tile showed playing within 5 s. Closed from inside the game at 09:01:29: the after-exit script wrote `9:01:29` and the play time went from 13 to 17 minutes, so the time across both forced ends was counted. While the adopted game ran the store held totalPlayed 12 with no lastPlayed, and the right value was written at the close.
rule: triage
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-windows.md; 88-VALIDATION.md handoff 2

### 33. A game with its own launcher counts as running until the whole game closes

steps:

1. Start a game whose first program opens a second one (a launcher window, then the game).
2. Let the launcher close, play a moment, then close the game.

expected: GameLib shows it as playing until the game itself is closed, not only the launcher.
result: issue — Total War: PHARAOH DYNASTIES (Steam, opens its own launcher first). Shown as playing the whole time through launcher close and play (`SteamGame.watch: appId 2951630 running: pids [30324, 35036]` at 09:05:49). After quitting the game the button never went back to Play: at 09:09 no process under the game folder was left and Steam's RunningAppID was 0, but the watch had logged nothing more. Stuck on playing after the game closed; a todo for triage in 99-21. Item 43 shows the same with ADOM, which has no launcher, so this is the end of any Steam game on Windows not being seen, not something particular to launchers; the launcher half of this item passed. Seen before it: the first Play, with the Steam client signed in to an account that does not own the game, started nothing and after 90 s ended Launching (`no process within start window`) without any message to the user — also a todo.
rule: if to hand
todo: 2026-12-25-steam-game-end-not-seen-on-windows.md
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-windows.md; 88-VALIDATION.md handoff 3

### 34. Desktop and Start menu shortcuts are made and removed

steps:

1. On a game's Install tab, turn on "Desktop & Start menu shortcuts".
2. Start the game from the desktop shortcut, then close it.
3. Turn the switch off again.

expected: a shortcut with the game's icon appears on the desktop and in the Start menu, starts the game, and both are gone after turning it off.
result: pass — Balrum (GOG): the switch made `Balrum.lnk` on the desktop (OneDrive Desktop) and in the Start menu, both pointing at `gamelib://launch?appName=1769415595&runner=gog`. The desktop shortcut started the game through the open GameLib (`link (windows pipe): started, cold=false`). Turning the switch off removed both files (the desktop needed F5 to redraw). The icon was the generic program icon, not the game's: see item 36. Bloody Hell's desktop shortcut, made automatically at its install, shows its own icon; it got no Start menu entry, matching `addStartMenuShortcuts: false`.
rule: triage
source: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md; 94-CONTEXT.md D-11

### 35. "Show in Steam" adds and removes a Steam shortcut

steps:

1. Close Steam. On a non-Steam game's Install tab, turn on "Show in Steam".
2. Start Steam and look in the library, then close Steam, turn the switch off and look again.

expected: Steam lists the game as a non-Steam game after the first start and no longer lists it after the switch is off.
result: pass — Bloody Hell (GOG): with Steam closed, "Show in Steam" on; Steam listed it as a non-Steam game at its next start. Steam closed, switch off; at the next start Steam no longer listed it.
rule: triage
source: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md

### 36. A GOG game's shortcut carries the game's own icon

steps:

1. Make the desktop shortcut for an installed GOG game, look at its icon, then remove it.

expected: the shortcut shows the game's own icon, not a folder or a blank one, and removing it leaves nothing behind.
result: issue — Balrum's shortcuts show the generic program icon: their IconLocation is `Balrum.exe,0`, and `Balrum.exe` holds no icon (ExtractIconEx count 0), while the game folder has GOG's own `goggame-1769415595.ico`, which is not used. Bloody Hell, whose exe holds an icon, shows its own. Removing left nothing behind (both .lnk files gone). A todo for triage in 99-21: fall back to `goggame-<id>.ico` when the exe has no icon.
rule: triage
todo: 2026-12-25-gog-shortcut-uses-an-exe-without-an-icon-on-windows.md
source: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md

### 37. Moving a game with a locked file fails quickly and loses nothing

steps:

1. Pick a small disposable installed game. Claude writes a PowerShell line that holds one of its files locked; run it and leave it
   open.
2. On the Install tab, press "Move…" and pick an empty folder. Time how long the answer takes.
3. Check the old folder. Then close the PowerShell window and move the game again.

expected: with the file locked, the move ends quickly, without hanging, with a failure message and the old folder is still complete; without the lock it succeeds, and the old folder is removed only after the whole game is in the new one.
result: pass — Bloody Hell (GOG, 235 files, 448 MB), `UnityPlayer.dll` held open with FileShare None. The move to an empty gate folder failed in about 20 s with an error (`robocopy exited with code 9`); the old folder was complete (235 of 235, no file changed) and GameLib still listed the old path. Lock released, moved again to the same folder: finished at 09:21:26, the old folder is gone, the new one holds all 235 files and GameLib lists the new path. GOG's setup ran elevated once more (one permission prompt) and rewrote `unins000.dat` and `Launch Bloody Hell.lnk` for the new path; every other file is byte-size identical. Seen: the failed move left its partial copy (234 files) in the target and did not clean it up; the second move completed over it. A todo for triage in 99-21.
rule: triage
source: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md; 98.2-UAT.md test 9

### 38. A link handed to a second copy reaches the open GameLib

steps:

1. With GameLib open, run the line Claude writes out: the installed `GameLib.exe` with
   `"gamelib://launch?appName=<installed game>&runner=<store>"`.
2. Stop the game.

log: the `link` line in `gamelib.log` names the source "windows pipe".

expected: the open GameLib starts the game, no second window appears, and the log shows the link arrived through the Windows pipe.
result: pass — run through item 34's desktop shortcut, which hands `gamelib://launch?appName=1769415595&runner=gog` to the installed GameLib as a second copy (via explorer.exe). The open GameLib started Balrum, no second window appeared, and the log reads `link (windows pipe): started, cold=false` then `Launching Balrum (1769415595)`. The game was then closed from inside it.
rule: triage
source: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md; 98.4-UAT.md test 16

### 39. No Visual C++ box on a machine that has the runtime

steps:

1. Start GameLib on your machine, which has the Microsoft Visual C++ 2022 runtimes, and wait one minute.

expected: no box about Microsoft Visual C++ runtimes appears.
result: pass — the machine has the Visual C++ 2015-2022 x64 runtime (14.52.37025). Over five starts of 0.16.0, each lasting well past a minute, no Visual C++ box appeared, and each start logged `VCRuntime is installed (6 matching entries, probe ~1.4-1.6 s)`.
rule: triage
source: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md; 98.4-UAT.md test 17

### 40. The Visual C++ box appears on a machine without the runtime

steps:

1. On a Windows without the Visual C++ 2022 runtimes (a fresh virtual machine or Windows Sandbox), install and start 0.16.0.

expected: a box says the Visual C++ runtimes are missing and offers "Download now".
result: skipped — not run: needs a Windows without the Visual C++ 2022 runtimes (Windows Sandbox or a fresh virtual machine); a todo keeps it.
rule: if to hand
todo: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md
source: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md; 98.4-UAT.md test 17

### 41. Covers and artwork show, also after a restart

steps:

1. Look at covers in the library and at the pictures on a game page for each store.
2. If a game page lets you choose other artwork, choose one.
3. Close GameLib, then reply done.
4. Start it again and look once more.

expected: every cover and picture shows, none is a broken image, and a chosen picture is still there after the restart.
result: pass — library covers and the game-page pictures for each store show, none broken, after several restarts of 0.16.0 during this sitting. Choosing other artwork was not tried, so the "still there after the restart" half is not shown.
rule: triage
source: 86-CONTEXT.md D-16

### 42. Humble sync through the hidden window shows your keys

steps:

1. Open Humble Keys and press "Sync now". Sync only, reveal nothing: do not press reveal or redeem on any key.
2. If no keys appear and no error either, disconnect Humble, sign in again and sync once more; say that you had to.
3. If a Cloudflare check page, or an error naming one, appears, say so.

expected: the sync ends and lists your Humble keys without opening a visible window.
result: issue — no visible window opened, but the sync never ends with keys: Humble Keys shows "No Humble keys yet". Every sync on this machine stops at `Humble library: page 4 failed: action failed: timeout` (pages 2 and 3 each needed a fresh page after 8 s without an answer), on 0.16.0 and the same on 0.15.6 (08:13:51). The key cache has been empty since 2026-11-11 and `humble_sync.json` has no `syncedAt` (`syncError=network`), which is why item 22's banner had no time ("showing data from ago"). Nothing was lost over the upgrade. Not disconnected and signed in again, since the sign-in is healthy and the failure is the page fetch. A todo for triage in 99-21.
rule: triage
todo: 2026-12-25-humble-sync-times-out-at-page-4-on-windows.md
source: 94-CONTEXT.md D-11; 94-VALIDATION.md (WebView2, the 2 MB address limit, the referrer)

### 43. A real Steam game: library, install, play, uninstall

steps:

1. Refresh the Steam library and check that installed games are marked installed, matching the Steam client.
2. Install a small disposable Steam game from GameLib, play it for a minute and close it.
3. Uninstall it from GameLib.

expected: the library matches Steam, the game installs with visible progress, starts, its play time is recorded, a waiting update is shown if Steam has one, and uninstall removes it in both GameLib and Steam.
result: issue — ADOM (Steam 333300). After Refresh the installed games matched the Steam client. It installed from GameLib with visible progress (signed-in CM logon, depot download 09:31 to 09:49, Steam adoption recorded), and Play started it (`running: pids [35500]` 9 s after launch). Quit from inside the game: GameLib stayed on playing until Stop was pressed (`ending Playing state … (no-process)`), the same as item 33 with a game that has no launcher, so the end of a Steam game is not seen on Windows; no play time was recorded for the session (the page shows the account's earlier 438 h 35 m, last played last month). Uninstall from GameLib removed the files and the ACF, but on Windows it deletes them itself (`Steam helper unavailable for appId 333300 (unsupported-platform); deleting in GameLib`), so the running Steam client went on listing ADOM as installed until Steam was restarted. No waiting update to show. Both are todos for triage in 99-21. Seen, not GameLib's: at quit ADOM itself reported "could not remove directory …\OneDrive\Documents\ADOM/…/tmpdata/3550: Access is denied".
rule: triage
todo: 2026-12-25-steam-game-end-not-seen-on-windows.md
source: 89-CONTEXT.md D-23; 90-CONTEXT.md D-21

### 44. The Epic overlay works in a game

steps:

1. In the store settings, install the EOS Overlay, then turn "EOS overlay" on for an Epic game that supports it.
2. Play the game and press Shift+F3.
3. Turn it off again and start the game once more.

expected: the Epic overlay opens inside the game while it is on, and not after it is turned off.
result: skipped — not run: needs an installed Epic game built with Epic Online Services. The overlay installed from the store settings (247 MB, progress shown) and reads enabled (item 45), but the only Epic game to hand, Our Free World Demo, ships no `EOSSDK` library, so Shift+F3 opened nothing, as expected for it. On Windows the overlay is enabled for every game at once, so there is no per-game "EOS overlay" switch, unlike on Linux. A todo keeps it.
rule: triage
todo: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md
source: 91-CONTEXT.md D-05 and D-06

### 45. What `eos-overlay info` prints on Windows

steps:

1. After item 44, Claude writes a line that runs GameLib's own legendary with `eos-overlay info`; run it and paste only the
   line names, the Yes or No values and the exit code, with paths and account data removed.
2. Open the EOS Overlay panel in Settings and compare what it says.

expected: the command succeeds, and the panel's installed state, version and enabled state agree with what the command prints.
result: pass — GameLib's own `legendary.exe eos-overlay info` (with GameLib's LEGENDARY_CONFIG_PATH) exited 0 and printed: Installed version 1.3.8++EOSSDK+Release-Overlay-CL-59787405-Windows; one overlay installation (GameLib's tools folder); Overlay enabled: Yes; two Vulkan layers enabled (Win32, Win64). The Settings panel shows installed yes, version 1.3.8, enabled on, which agrees.
rule: triage
source: 91.2-CONTEXT.md D-54

### 46. Real Epic output is read correctly

steps:

1. Install a small Epic game, watch the progress, then run Verify and Repair on it and uninstall it.
2. Claude reads the Epic runner log in the `runners` folder beside `gamelib.log`.

log: paste only command names, exit codes and redacted lines; no token, account id or e-mail address.

expected: size, progress and speed show sensible numbers during the download, and each action ends as done with no error in the Epic log.
result: issue — Trash Goblin (Epic, 1801.70 MiB download, 5628.17 MiB installed). Size, progress and speed looked sensible; installed 10:27 to 10:50 (`Finished installing`, no error in its install.log). "Verify" is one action, Verify and Repair: it ran `legendary repair` 11:14 to 11:19, found `File does not match hash: "TrashGoblin_Data/resources.assets.resS"` (1 corrupted, 0 missing), downloaded it again and ended `Finished repairing`. But the page gave no feedback at all: the button pulsed for about 4.5 minutes and stopped, with no result message. The corrupt file in a fresh install most likely comes from C: running full (0 bytes free) at 10:28 to 10:30 during item 52's Rust build, while the install was writing; that the install still ended as success is worth a look. Uninstall ended with no error and the game is gone from legendary's installed list and the disk. The Epic runner log `logs\runners\legendary.log` was last written 2026-12-07, so 0.16.0 does not write it (the GOG one is current); the per-game install.log and repair.log were read instead. Todos for triage in 99-21: no feedback after Verify; legendary.log not written.
rule: triage
todo: 2026-12-25-verify-and-repair-ends-without-any-feedback.md
source: 91-CONTEXT.md D-05

### 47. Real GOG output is read correctly, with one permission prompt

steps:

1. Install a small GOG game that runs a setup step, count the Windows permission prompts, play it, then uninstall it.
2. Claude reads the GOG runner log.

log: paste only command names, exit codes and redacted lines; no token, account id or e-mail address.

expected: progress shows sensible numbers, setup asks for Windows permission once, the game starts, and uninstall removes it with no error in the GOG log.
result: pass — Empire Earth Gold Edition (GOG 1207658777, version 2.0.0.2974). Progress looked sensible; the install finished 11:52:58 with no error in its install.log. Setup asked for Windows permission once: `Running 2 elevated steps under one prompt` (the game's setup and a `/silent` redistributable). It started from Play (11:54:27) and closed from inside. Uninstall ran GOG's own uninstaller elevated (`/VERYSILENT … /KEEPSAVES`, one more prompt) and removed it from GameLib's installed list. The GOG runner log `logs\runners\gog.log` is current and holds no error. Seen: paused at 11:29:55 and resumed at 11:35:53, the download was listed as finished 3 s later with nothing installed; the next start of the install (11:36:07) ran the Galaxy redistributables a second time before downloading. A todo for triage in 99-21 (resume of a paused GOG download).
rule: triage
source: 92-CONTEXT.md D-15

### 48. Real Amazon output is read correctly

steps:

1. Install a small Amazon game, play it, then uninstall it.
2. Claude reads the Amazon runner log.

log: paste only command names, exit codes and redacted lines; no token, account id or e-mail address.

expected: progress shows sensible numbers, the game starts, and uninstall removes it with no error in the Amazon log.
result: skipped — not run: the only uninstalled Amazon game (Caravan SandWitch) would take most of the day on this connection. Amazon output was still read live in this sitting: the 0.15.6 to 0.16.0 upgrade kept Squirrel with a Gun and Kiborg installed and nile's library sync and sign-in probe ran at each start with no error. A todo keeps the install, play and uninstall run.
rule: triage
todo: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md
source: 92-CONTEXT.md D-15

### 49. An old GOG game (version 1) sets up correctly

steps:

1. Install an older GOG game whose download list says version 1. Claude confirms the version from the GOG log.
2. Claude writes out the setup step GameLib ran, and the same step with the game's product id in place of the language word;
   run the second by hand and compare.

expected: the game's setup finishes and the game starts; whether the two forms of the setup step behave differently is written down.
result: skipped — not run: needs an owned GOG game in the old version 1 format. GOG's public build list shows version 2 for the newest builds of every GOG game in the operator's library (nine titles, looked up 2026-12-24).
rule: if to hand
todo: 2026-12-12-gog-v1-setup-passes-the-language-as-productid.md
source: 2026-12-12-gog-v1-setup-passes-the-language-as-productid.md

### 50. The installer signature check reads a signed program

steps:

1. This needs a checkout of the repository, the Rust toolchain and PowerShell 7 at `C:\Program Files\PowerShell\7\pwsh.exe`.
   Without that exact program the test passes without checking anything, so look for it first and record "not run" if it is
   missing.
2. In `src-tauri`, run
   `cargo test -p gamelib-legendary --test golden_flows_install -- --ignored the_production_signer_check_reads_a_signed_program`.

expected: one test runs and passes: the check reads Microsoft Corporation as the signer of PowerShell.
result: skipped — not run: needs PowerShell 7 at `C:\Program Files\PowerShell\7\pwsh.exe`, which is not installed on this machine (looked for 2026-12-25); without it the test would pass without checking anything. A todo keeps it.
rule: if to hand
todo: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md
source: 2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md; 91.2-CONTEXT.md D-54

### 51. An EA or Ubisoft title installs its launcher after the signature check

steps:

1. Install an Epic game that needs the EA App or Ubisoft Connect.
2. Claude reads the Epic runner log and `gamelib.log`.

expected: the launcher's installer is downloaded fresh, passes the signature check and runs, and the game is recorded as installed.
result: skipped — not run: needs an owned Epic game that installs through the EA App or Ubisoft Connect. None of the operator's 20 Epic entries names a third-party launcher (looked up 2026-12-24).
rule: if to hand
todo: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md
source: 2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md; 91.2-CONTEXT.md D-54

### 52. The tests build and pass on Windows

steps:

1. This needs a checkout of the released code and the developer tools. Claude gives the commands for the Rust and the
   TypeScript tests and reads the summary lines.

expected: both sets of tests build and finish with no failure.
result: issue — run on main, whose `src/` and `src-tauri/` are identical to tag v0.16.0, after deleting the stale `src-tauri/binaries/` and `build/main/` (sidecar leftovers) and `pnpm install`. TypeScript (`pnpm test:ci`): 645 of 656 suites pass, 11 fail (37 of 13,365 tests), all of them Windows-only harness faults, not product faults: path separators (`\` against `/`) in nordLightPalette, steamclientLayerNotice, sharedBridgeBottleRetired, rendererZodGuard, labelSuiteI18nCensus, storeEmbedSingleOpener and pruneStaleHelperBinaries; and runTsSignals, signMachOResources, verifyRunnerBundle and buildDrmNativeParts, which need macOS or native tools. Rust (`cargo test --workspace`): two first tries could not build because C: ran full (the 104 GB `src-tauri/target` grew until 0 bytes were free, `paging file is too small`, LNK1102); after `cargo clean` it was built with CARGO_TARGET_DIR on D: and ran 10,488 passed, 1 failed, 13 ignored over 600 test programs. The failure, `gamelib-steampoll` `tests/adoption.rs` `on_windows_a_changed_steam_pid_is_never_adopted`, fails each time: it expects the signed-in reading `None` and gets `Some(true)`, most likely because it reads this machine's real Steam sign-in (Steam was running and signed in) rather than only its scripted rig. Todos for triage in 99-21: the Windows test harness faults, and the steampoll test isolation.
rule: if to hand
todo: 2026-12-25-windows-test-harness-faults-in-jest-and-steampoll.md
source: 2026-12-21-phase-99-windows-checks-carried-from-the-98-family.md; 98.2-VERIFICATION.md human item 10

### 53. Update to 0.16.1: the box appears and "Not now" changes nothing

steps:

1. 0.16.0 is installed and closed, and 0.16.1 is published. Start GameLib and wait about 15 seconds after the window is
   ready.
2. Read the box out, then press "Not now".
3. Check the version in Settings, System Information, and look at the Download Manager.
4. Close GameLib, then reply done.

log: `updater: 0.16.1 offered`.

expected: a box says that version 0.16.1 is available, with the buttons "Not now" and "Install"; after "Not now" GameLib is still 0.16.0 and nothing was downloaded or changed.
result: pass — on 2026-12-27 the published 0.16.0 (third-draft setup) said 0.16.1 is available; after "Not now" Settings still showed 0.16.0. Log `(08:54:35) updater: 0.16.1 offered`, no download line, and `gamelib-shell.exe` unchanged. The console windows still open at start: their fix is in 0.16.1, not 0.16.0. Log kept as `GameLib-gate-99\logs\w53-gamelib.log`.
rule: must pass
source: 99-CONTEXT.md D-02, D-09

### 54. Update to 0.16.1: closing GameLib right after "Install" leaves a working app

steps:

1. Start GameLib and wait for the box.
2. Press "Install" and close GameLib at once, then reply done.
3. Start GameLib again. When the box comes, press "Not now", close GameLib, then reply done.
4. If the update was faster than you and 0.16.1 came up, that is not a failure: install 0.16.0 again from its setup file and
   try this item once more.

expected: the next start is a 0.16.0 that works as before, with the same stores signed in, and it offers 0.16.1 again.
result: pass — "Install" then close at once: `(08:56:54) quit (window close): started`, `updater: the download failed`, `exit finished in 381 ms`; `gamelib-shell.exe` stayed 0.16.0, unchanged. The next start was a working 0.16.0 with all five stores healthy (`gog humble legendary nile steam`), and it offered 0.16.1 again (`08:58:10`); "Not now" pressed. Logs `w54-run1-gamelib.log`, `w54-run2-gamelib.log`.
rule: must pass
source: 99-CONTEXT.md D-02

### 55. Update to 0.16.1: the new version is installed and running

steps:

1. Start GameLib, wait for the box and press "Not now".
2. Start the download of a large Epic, GOG or Amazon game (not Steam: a Steam download waits for you after a restart).
3. While it runs, close GameLib and answer Yes to the question about the download, then reply done.
4. Start GameLib again and touch nothing: the download goes on by itself, then the box comes.
5. Press "Install". GameLib first fetches the update, then asks about the running download. Answer Yes and wait. The
   installer's own window appears for a moment; SmartScreen may warn.
6. Check the version, the signed-in stores (sync only on Humble, reveal nothing), the five settings, the library and the
   Download Manager. In Windows' list of installed programs look for GameLib, and in Task Manager repeat item 26.
7. Close GameLib (answer Yes if it asks about the download), then reply done.

log: in the order `updater: 0.16.1 offered`, the download going on before it, and the question about the download only after
the package was fetched.

expected: GameLib downloads the update, asks about the running download, and after Yes closes and comes back as 0.16.1, with the same stores signed in, the same settings, library and Completed list, the game still in the download list, one GameLib in the installed programs and no old process.
result: pass — the running download was Caravan SandWitch (Amazon; a GOG Alan Wake added by mistake was cancelled first). Closed with Yes: `stays in the download queue`. Next 0.16.0 start: the download went on at 09:03:08, then `updater: 0.16.1 offered` at 09:03:19; after "Install" the question about the download came only after the update was fetched (operator; 0.16.0 does not log the fetch), Yes, and GameLib came back as 0.16.1. Checked by Claude: `gamelib-shell.exe` 0.16.1; one GameLib (0.16.1) in the installed programs; all five stores healthy; `config.json` and `store/config.json` identical to a snapshot taken before; Completed list 35 before and after; queue unchanged (Caravan SandWitch, Galaxy Common Redistributables), Caravan SandWitch going on by itself at 09:04:15; no old GameLib, Node or sidecar process. No console windows on the first 0.16.1 start. Logs `w55-run1-gamelib.log`, `w55-run2-gamelib.log`.
rule: must pass
source: 99-CONTEXT.md D-02, D-03; 2026-12-17-phase-99-finished-list-survives-an-upgrade.md

### 56. Update to 0.16.1: a second start shows no box

steps:

1. Start the updated GameLib and wait one minute.

log: `updater: up to date`.

expected: no update box appears and GameLib is still 0.16.1.
result: pass — the second start of the updated GameLib showed no box in one minute; log `(09:06:19) updater: up to date`, `gamelib-shell.exe` still 0.16.1.
rule: must pass
source: 99-CONTEXT.md D-02

### 57. Update to 0.16.1: a gamelib link opens the running copy

steps:

1. Leave the updated GameLib open.
2. Claude writes out the line `Start-Process 'gamelib://launch?appName=<installed game>&runner=<store>'`; run it in
   PowerShell.
3. Stop the game.

expected: the GameLib that is already open takes the link and starts the game, and no second GameLib appears.
result: pass — `Start-Process 'gamelib://launch?appName=1769415595&runner=gog'` (Balrum) was taken by the open 0.16.1 (`(09:07:24) link (windows pipe): started, cold=false`), which launched Balrum; no second GameLib (one `gamelib-shell.exe`). Issue: a console window (System32) opened beside Balrum, from gogdl, which the 0.16.1 fix leaves visible on game launches. The operator closed it twice instead of the game: gogdl ended with `0xC000013A` (`-1073741510`, console closed) at 09:07:53 and 09:09:47, and once GameLib showed an error box (`A link launch failed, showing the error box`; the operator read it as "could not close game"). The run at 09:08:09 ended cleanly. Todo `2026-12-27-gog-game-launch-shows-a-console-window-on-windows.md`. Log `w57-gamelib.log`.
rule: must pass
source: 99-CONTEXT.md D-02

## Sitting L: Linux

Keep the AppImage in a folder you can write to, under one fixed name, and make it executable (`chmod +x`). If closing the
window only hides GameLib, close it from the tray icon menu.

### 58. Version 0.15.6 is installed, signed in and noted

steps:

1. Download the 0.15.6 AppImage from its draft release, put it at its fixed place and start it.
2. Do steps 2 to 6 of item 1 here: sign in to all five stores, save the two API keys, note the five settings values, one
   installed game per store, the Completed downloads and one waiting download (paused by hand, or a Steam download).
3. Close GameLib, then reply done.

expected: 0.15.6 starts with every store signed in, and the signed-in stores, the five setting values, the Completed list, the waiting download and one installed game per store are all written down before GameLib is closed.
result: issue — on 0.15.6 (AppImage) Epic and GOG could not sign in, on the old profile and again on an empty one. Both runners exit 1 with no output (`gogdl auth` already at boot, and `auth --code`; `legendary auth --code`), while the bundled `gogdl` run by hand in an empty folder exits 0. Steam, Amazon and Humble signed in. Noted from memory (not read back from the screen): theme changed, desktop shortcuts switched on; saved config shows language en, default path `~/Games/GameLib`, 0 workers, shortcuts on. Completed: Avernum 6, Age of Decadence. Waiting: a Steam download paused by hand (Age of Wonders III, from memory). Installed games exist for Steam only. Also seen: Quit (window and tray) shows the confirmation but GameLib does not exit while a Steam download runs, until the download is paused. Data copy and logs are in the private gate folder `~/GameLib-gate-99`. Causes found later in the sitting: the AppImage passes its `PYTHONHOME` to both helpers (todo `2026-12-25-epic-and-gog-helpers-die-inside-the-appimage-pythonhome.md`), and Yes in a two-button box counts as a dismissal (todo `2026-12-25-yes-in-a-two-button-box-counts-as-dismissed-on-linux.md`). Nothing was fixed. Re-check on the second 0.16.0 draft (`ea01647234`, 2026-12-25): Epic signed in and listed 20 entries with nothing done by hand, so the AppImage fault is gone. GOG failed once more for a new reason: `gog_store` does not exist on a new profile and gogdl cannot save the sign-in. After the folder was made by hand GOG signed in and listed 10 games (`gog:healthy humble:healthy legendary:healthy nile:healthy steam:healthy`). Todo `2026-12-25-first-gog-sign-in-fails-because-gog-store-is-missing.md`; it needs a fix and a new draft. **Third 0.16.0 draft (`d89a33d213`, 2026-12-25): the first GOG sign-in passes.** With `gog_store` moved away GameLib started signed out of GOG; the operator signed in, the log says `Login Successful`, the library was read, and the new folder is `drwx------` and holds `auth.json`.
rule: must pass
source: 99-CONTEXT.md D-01; 85-CONTEXT.md D-10

### 59. Put the 0.16.0 draft in place of 0.15.6

steps:

1. Download the 0.16.0 AppImage from its draft release, copy it over the old file under the same name and make it executable.
2. Start it and open Settings, System Information. Watch this first start for any sign-in, password or keyring box (item 60).

expected: GameLib starts from the same place, shows its library, and System Information shows 0.16.0.
result: pass — the 0.16.0 AppImage was put over the 0.15.6 file under the same name; it started and System Information shows 0.16.0. The three stores signed in on 0.15.6 (Steam, Amazon, Humble) were still signed in. Epic and GOG, which could not sign in on 0.15.6, still fail on 0.16.0 with the same runner exits (`gogdl auth --code`, `legendary auth --code`, both code 1), so that failure is not new in 0.16.0.
rule: must pass
source: 99-CONTEXT.md D-01

### 60. No password or sign-in box on the first start

steps:

1. From the first start on, watch for any box that asks you to sign in or to unlock the keyring. A keyring that your desktop
   normally unlocks at login and asks for anyway is worth noting; say what it says before you answer it.
2. Open each store's library, press Refresh, open Humble Keys and press "Sync now" (sync only, reveal nothing), and open the
   Settings page with the two API keys.

expected: no box asks for a password or a sign-in, neither at the start nor during any of these actions.
result: pass — no password, sign-in or keyring box appeared at the first start or while each store library was refreshed, Humble Keys was synced (47 items, 38 keys cached, no errors, nothing revealed) and Settings was opened. The log shows one keyring read for the Steam token (`outcome=found`) and no other prompt.
rule: must pass
source: 85-CONTEXT.md D-10

### 61. Every store is still signed in

steps:

1. Look at each store's sign-in state, Refresh, and press "Sync now" on Humble Keys (sync only, reveal nothing).
2. Claude reads Steam's stored user data on disk, without printing it, and compares it with what was there before.

expected: Epic, GOG, Amazon, Steam and Humble are signed in without signing in again, Steam's stored data names the same account as before, and both saved API keys still read as saved.
result: pass — Steam, Amazon and Humble were signed in without signing in again (`humble:healthy nile:healthy steam:healthy`), Refresh and the Humble sync worked (47 items, 38 keys), and Steam's stored data (`steam_store/config.json`) hashes identically to the 0.15.6 copy, with the Steam token found in the keyring. Epic and GOG were not signed in on 0.15.6 and still cannot sign in (item 58, 59). No API keys were saved on 0.15.6, so there was nothing to compare.
rule: must pass
source: 85-CONTEXT.md D-10; 99-CONTEXT.md D-01

### 62. Settings and library are unchanged

steps:

1. Compare the five settings values and the installed games with the ones noted in item 58.

expected: all five settings have the noted values, every store lists its games, and the same games are marked installed.
result: pass — the user compared the five settings and the Steam library with item 58: all match and the same games are marked installed. Only Steam holds installed games; Epic and GOG list none because they could not sign in.
rule: must pass
source: 99-CONTEXT.md D-01

### 63. The finished list and the queue are the same

steps:

1. Open the Download Manager and compare Completed and the waiting entry with the list noted in item 58.

log: known from the Mac sitting (item 6): 0.15.6 does not store that a download was paused, so the first start of 0.16.0 resumes it.
Record it as seen; pause it again and check that it stays paused over the next start.

expected: the Completed entries and the waiting download look exactly as noted before the new file was put in place.
result: pass — the Completed entries (Avernum 6, Age of Decadence) are unchanged and the hand-paused Steam download is still paused at the first start of 0.16.0; it did not resume by itself here, unlike the Mac (item 6), which paused a GOG download. The pause also survived the next restart (item 66).
rule: must pass
source: 2026-12-17-phase-99-finished-list-survives-an-upgrade.md; 99-CONTEXT.md D-03

### 64. A running download goes on by itself after a restart

steps:

1. Start the download of a large Epic, GOG or Amazon game (not Steam) and do not pause it.
2. While it runs, close GameLib and answer Yes to the question about the download, then reply done.
3. Start GameLib again and touch nothing for one minute. Afterwards remove the download, or let it finish.

expected: within about half a minute, with no click at all, the download is running again from where it left off.
result: pass — 2026-12-27, Pop!_OS 22.04, local AppImage of `e373264be9`, Caravan SandWitch (Amazon, 3.04 GB). Closed with Yes at 4.4% (`stays in the download queue`, exit finished in 406 ms); at the next start the install began again 11 s after the shell came up. The progress began at 0%: finished files were kept, half-finished ones seemed to start over (todo `2026-12-27-amazon-download-starts-half-finished-files-over-after-a-restart.md`). The download then ran to its end.
rule: triage
todo: 2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md
source: 99-CONTEXT.md D-02 (the install item of this sitting can only be done if this works)

### 65. No Node and no sidecar while GameLib runs

steps:

1. With GameLib open, Claude gives a line that lists the processes GameLib started; run it and paste the names.

expected: GameLib has started no `node` and no `gamelib-sidecar` process.
result: pass — with 0.16.0 running, the process tree under the AppImage holds only `gamelib-shell` and its `--gamelib-reaper`. `pgrep -x node` and `pgrep -f gamelib-sidecar` find nothing; the `node` processes on the machine belong to VS Code and the repo's graph hook, not to GameLib.
rule: must pass
source: 99-CONTEXT.md D-07

### 66. A start against today's feed offers no update

steps:

1. Check that "Check for GameLib Updates on Startup" is on, close GameLib, then reply done.
2. Start the AppImage again and wait one minute.

log: `updater: up to date`.

expected: no update box appears, and GameLib's log says it is up to date.
result: pass — the start against today's feed showed no update box and the log reads `updater: up to date`. The restart before it took 4 ms to quit (no download had to be paused first), and the hand-paused Steam download was still paused after the restart.
rule: must pass
source: 99-CONTEXT.md D-09

### 67. A real Linux game starts from Play, shows its status and stops

steps:

1. Press Play on an installed native Linux game that is a real title.
2. Watch the game page while it starts and runs, then stop it with the Playing (Stop) button.

expected: the game starts, GameLib shows it as launching and then playing, and Stop closes the game and returns the button to Play.
result: pass — ADOM (Steam, 333300) was started with Play, showed its status and closed with Stop, as the user reports. The log agrees: launched through `steam://rungameid`, seen running 38 seconds later under its own install folder, then ended by `SteamGame.stop` with SIGTERM to that one process.
rule: triage
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md; 88-VALIDATION.md handoff 1

### 68. Closing GameLib while a game runs asks first

steps:

1. Start a game, wait until it shows as playing, then close GameLib.
2. Read the question and say yes, then reply done.

expected: GameLib asks before closing and names the running game; after yes, both the game and GameLib are gone.
result: pass — on the second 0.16.0 draft (`ea01647234`, 2026-12-25), with xclock as the sideloaded game: closing the window asked, Esc kept both open, yes closed both. On the first draft: GameLib asked and named ADOM, but after yes neither GameLib nor the game closed. The log says `quit (window close): stayed`, and both processes were still running. On Linux the second button of a two-button box is read as a dismissal; same as the quit seen on 0.15.6 in item 58, so not new in 0.16.0. Todo `2026-12-25-yes-in-a-two-button-box-counts-as-dismissed-on-linux.md`.
rule: triage
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md; 88-VALIDATION.md handoff 1

### 69. Play time is recorded and the after-exit script runs

steps:

1. Start GameLib again. In the game's settings, in the Scripts card, set "After exit" to a script Claude writes out, which creates a small file.
2. Note the play time, play for about two minutes, then close the game from inside the game.
3. Look at the play time and for the file. Remove the script setting afterwards.

expected: the play time has grown by about the time you played, and the script's file exists with the time the game closed.
result: pass — with stand-ins for a real title, because Epic and GOG cannot sign in here and the installed native games are Steam's. Play time: `/usr/bin/xclock` added as a sideloaded game ran from 14:47:53 to 14:51:27 and shows 4 minutes (3 min 34 s, rounded). Script: a sideloaded entry for ADOM's own program, which handed over to Steam and exited at once, ran the after-exit script at 14:43:58, the second it ended. The two were not seen in one session (no script was set for the clock). For ADOM as a Steam game the script never ran, and its play time showed only after a manual Refresh: todo `2026-12-25-scripts-card-shown-for-steam-games-but-scripts-never-run.md`.
rule: triage
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md; 88-VALIDATION.md handoff 1

### 70. A running Linux game is picked up again after GameLib is force-ended

steps:

1. Start a native game and wait until it shows as playing.
2. Claude gives a line that force-ends only GameLib; run it. The game must keep running. Then reply done.
3. Start GameLib again, then close the game from inside the game.

expected: the game survives, GameLib shows it as playing again, and when it closes the play time is recorded.
result: pass — with `/usr/bin/xclock` as the sideloaded stand-in of item 69, not a real title. Only `gamelib-shell` was ended (SIGKILL by PID); the clock kept running. The next start logged `launch re-adoption: 1 adopted`, and both the library tile and the game page showed Playing without a click. Closing the clock at 14:55:42 brought Play back, ran the after-exit script at that second and took the play time from 4 to 7 minutes, so the time across the forced end was counted.
rule: triage
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md

### 71. A Windows game starts under Wine or Proton and is picked up again

steps:

1. Press Play on an installed Windows game with a Proton (or Wine) version chosen, on a fresh Wine prefix if you can.
2. When it is playing, force-end only GameLib with the line from item 70, then reply done.
3. Start GameLib again, then close the game from inside the game.

expected: the prefix is made, the game starts, and after GameLib comes back it shows the game as playing and records the play time when the game closes.
result: pass — on the second 0.16.0 draft (`ea01647234`, 2026-12-25): Our Free World Demo (Epic, Windows) with GE-Proton-latest: a new prefix was made and the game started. Only GameLib was then ended (SIGKILL by PID); the game, Proton and wineserver lived on. After the restart GameLib showed it as playing, went back to Play when the game closed, and showed a play time. On the first draft: a Windows game does not start at all. Avernum 6 (its Windows program, sideloaded) with GE-Proton-latest was tried twice; the launch log ends in Python's `No module named 'encodings'`, because the AppImage's `PYTHONHOME` reaches umu. GameLib showed no error. It had first said that `Default Wine - Not Found` was missing and offered GE-Proton-latest; yes was accepted there. The re-adoption half could not be tested. This stops games from starting, so by the rule it counts as `must pass`. Todo `2026-12-25-epic-and-gog-helpers-die-inside-the-appimage-pythonhome.md`.
rule: triage
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md; 88-VALIDATION.md handoff 5

### 72. A game runs inside gamescope

steps:

1. With gamescope installed, turn on gamescope in a game's settings and press Play.

expected: the game runs inside a gamescope window with the chosen size, and closing it returns the button to Play.
result: skipped — not run: needs gamescope, which is not installed here; kept by todo `2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md`.
rule: if to hand
todo: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md; 88-VALIDATION.md handoff 4

### 73. A Proton game starts through umu

steps:

1. With umu available and "Disable umu" off, start a Windows game with a Proton version. Claude reads the game's launch log.

expected: the game starts, and its launch log shows it was started through `umu-run`.
result: pass — on the second 0.16.0 draft (`ea01647234`, 2026-12-25): the launch log shows umu-launcher 1.4.4 running GE-Proton11-19 through `umu_run.py`, and the game started. The umu and pressure-vessel processes hold no `.mount_GameLi` path and no PYTHONHOME. On the first draft: the launch log shows the game was started through `umu_run.py`, which GameLib downloaded itself, but it crashed at once and the game did not start (item 71). Todo `2026-12-25-epic-and-gog-helpers-die-inside-the-appimage-pythonhome.md`.
rule: if to hand
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md; 88-VALIDATION.md handoff 4

### 74. MangoHud and GameMode are applied

steps:

1. With both installed, turn on "Enable Mangohud" and "Use GameMode" in a game's settings and press Play.
2. While it runs, run the line Claude gives to ask whether GameMode is active.

expected: the MangoHud overlay shows over the game, and GameMode reports that it is active.
result: pass — 2026-12-27, Pop!_OS 22.04. GameMode on the installed 0.16.1: `gamemoded -s<pid>` named Endless Sky's processes as registered. MangoHud failed there (every game stopped at once), was fixed in `e457b6aaa4`, and in a local AppImage of `e373264be9` the overlay showed over the Schedule I Free Sample (64-bit DirectX 11, Proton). OpenGL and 32-bit games start without the overlay with this distribution's MangoHud 0.6.5. Todo `2026-12-27-mangohud-on-stops-every-game-on-ubuntu-22-04.md`, closed.
rule: if to hand
todo: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md
source: 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux.md; 88-VALIDATION.md handoff 4

### 75. Wine Manager downloads Proton and Wine versions

steps:

1. Open the Wine Manager, download one GE-Proton and one Wine-GE version, and start a game with one of them.
2. Remove the ones you downloaded only for this.

expected: each download shows progress, ends as installed, can be chosen for a game, and removal deletes it.
result: pass — on the second 0.16.0 draft (`ea01647234`, 2026-12-25): GE-Proton-latest and Proton-CachyOS-latest both ended as installed (1.6 GB each on disk, log `Finished installation of wine version` for both), and a game started with GE-Proton. Removal was checked on the first draft. On the first draft: Linux now offers GE-Proton and Proton-CachyOS, no Wine-GE. GE-Proton-latest downloaded with progress, ended as installed, could be chosen for a game, and removing it deleted its folder and set the row back. Proton-CachyOS-latest failed while unpacking (`wine-tar failed with exit code 2`), because the system `xz` loads the AppImage's older liblzma (todo `2026-12-25-epic-and-gog-helpers-die-inside-the-appimage-pythonhome.md`), and nothing on the screen said so (todo `2026-12-25-failed-wine-version-install-gives-no-message.md`). No game started with either (item 71).
rule: triage
source: 87-CONTEXT.md D-13

### 76. The anti-cheat runtimes download

steps:

1. In a game's settings, turn on the EAC Runtime and the BattlEye Runtime. Answer a GameMode question as you like.

expected: each runtime is downloaded and installed with a progress message and no error.
result: pass — on the second 0.16.0 draft (`ea01647234`, 2026-12-25): both runtimes were downloaded and unpacked by the launch of item 71 with no error in the log (`battleye_runtime` 9.7 MB, `eac_runtime` 300 KB). The switches in the settings were not pressed. On the first draft: seen during the launches of item 71, which fetch both runtimes by themselves: `eac_runtime` and `battleye_runtime` each failed with `extract tar-failed`, twice. The switches in the settings were not tried. Todo `2026-12-25-epic-and-gog-helpers-die-inside-the-appimage-pythonhome.md`.
rule: triage
source: 87-CONTEXT.md D-13

### 77. ProtonDB and Steam Deck ratings show

steps:

1. Open the Ratings tab of a few Windows games, among them a well-known one.

expected: games that have a rating show a ProtonDB tier and a Steam Deck rating, and games without one show no wrong or empty value.
result: pass — the user opened the Ratings tab of Windows games in the Steam library and the ratings show. A game without a rating was not singled out.
rule: triage
source: 86-CONTEXT.md D-16 and D-30

### 78. Anti-cheat information shows only where it exists

steps:

1. Open one game known to use anti-cheat and one that does not.

expected: the first shows its anti-cheat status, and the second shows no anti-cheat line at all.
result: pass — on the second 0.16.0 draft (`ea01647234`, 2026-12-25), with Epic games: ARK: Survival Evolved shows its anti-cheat status, SOMA shows no line. For triage: a Steam game never shows the line, because the data is looked up by the Epic namespace only (`hasAnticheatInfo`).
rule: triage
source: 86-CONTEXT.md D-16

### 79. A real Steam game: library, install, play, uninstall

steps:

1. Refresh the Steam library and check that installed games are marked installed, matching the Steam client.
2. Install a small disposable Steam game from GameLib, play it for a minute and close it.
3. Uninstall it from GameLib.

expected: the library matches Steam, the game installs with visible progress, starts, its play time is recorded, a waiting update is shown if Steam has one, and uninstall removes it in both GameLib and Steam.
result: issue — uninstalling Avernum 6 (206060) from GameLib removed its folder and its ACF, but the running Steam client still lists it, as on Windows (item 43); todo `2026-12-25-steam-uninstall-on-windows-leaves-the-client-listing-it.md`. The rest passed, as the user reports: the installed marks match Steam, the install showed progress, the game played, Play came back by itself after quitting from inside, and the play time showed after a Refresh. The first Play failed because GameLib itself had started that Steam client, which had inherited the AppImage's environment; with Steam started from the desktop it ran in four seconds (todo `2026-12-25-epic-and-gog-helpers-die-inside-the-appimage-pythonhome.md`). The first uninstall was refused with nothing deleted, rightly: the test entry of item 71 pointed into the same folder. No waiting update was looked at.
rule: triage
todo: 2026-12-25-steam-uninstall-on-windows-leaves-the-client-listing-it.md
source: 89-CONTEXT.md D-23; 90-CONTEXT.md D-21

### 80. Desktop and app menu shortcuts, and "Show in Steam"

steps:

1. On a game's Install tab, turn on "Desktop & app menu shortcuts", start the game from the shortcut, then turn it off.
2. Close Steam, turn on "Show in Steam" for a non-Steam game, start Steam and look, then turn it off again.

expected: the shortcuts appear with the game's icon, start the game and are gone when turned off; Steam lists the game while "Show in Steam" is on.
result: pass — with the sideloaded clock: the desktop shortcut with its picture and the app menu entry appeared, the desktop one started the program, and it was gone after the switch was turned off. "Show in Steam" listed it after a Steam start and was gone after the next one. GNOME refused the desktop shortcut as untrusted until the user allowed it once: todo `2026-12-25-linux-desktop-shortcut-is-untrusted-until-allowed.md`. After the Steam restart Avernum 6 of item 79 was no longer listed as installed.
rule: triage
source: 94-CONTEXT.md D-11

### 81. Humble sync through the hidden window shows your keys

steps:

1. Open Humble Keys and press "Sync now". Sync only, reveal nothing: do not press reveal or redeem on any key.
2. If no keys appear and no error either, disconnect Humble, sign in again and sync once more; say that you had to.
3. If a Cloudflare check page, or an error naming one, appears, say so.

expected: the sync ends and lists your Humble keys without opening a visible window.
result: pass — "Sync now" on 0.16.0 ended with 47 of 47 orders, 38 keys and no error in the log, and the list is filled. The user mentioned no extra window and no Cloudflare page. No key was revealed.
rule: triage
source: 94-CONTEXT.md D-11; 94-VALIDATION.md (WebKitGTK, the 2 MB address limit, the referrer)

### 82. The Epic overlay works in a game

steps:

1. In the store settings, install the EOS Overlay, then turn "EOS overlay" on for an Epic game that has already been run once.
2. Play the game and press Shift+F3, then turn the overlay off again and start the game once more.

expected: the Epic overlay opens inside the game while it is on, and not after it is turned off.
result: pass — 2026-12-27, Pop!_OS 22.04, local AppImage of `e373264be9`, Trash Goblin (Epic, ships the EOS SDK). With the switch on (launch log `EOS Overlay: Enabled`) Shift+F3 opened the overlay in the game; after it was turned off (`eos-overlay disable`, then `EOS Overlay: Not enabled`) Shift+F3 did nothing. Earlier: on the second 0.16.0 draft (`ea01647234`, 2026-12-25): the EOS Overlay installed (247 MB, 1.3.8) and the switch turned it on for Our Free World Demo (launch log `EOS Overlay: Enabled`, legendary `Overlay enabled: Yes`, `OverlayPath` set in the prefix), but Shift+F3 did nothing. The demo ships no EOS SDK file, so it has nothing the overlay could attach to. Turning the switch off ran `eos-overlay disable`. The overlay window itself stays unproven: no installed game that uses it is to hand.
rule: triage
todo: 2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md
source: 91-CONTEXT.md D-05 and D-06

### 83. Turning the overlay on before the game's first run says why it cannot

steps:

1. Install an Epic game, or give one a new empty Wine prefix folder, and do not start it.
2. Turn "EOS overlay" on for it.

expected: a warning says the game's Wine prefix is not set up yet and to run the game once first; nothing else breaks, and after one run the switch works.
result: pass — on the second 0.16.0 draft (`ea01647234`, 2026-12-25): on the freshly reinstalled demo, whose prefix was removed, the switch answered "The game's Wine prefix is not set up yet. Run the game once, then try again." Nothing else broke. That the switch works after a run was seen in item 82, before the reinstall.
rule: triage
source: 91.2-CONTEXT.md D-54

### 84. What `eos-overlay info` prints on Linux

steps:

1. After item 82, Claude writes a line that runs GameLib's own legendary with `eos-overlay info`; run it and paste only the
   line names, the Yes or No values and the exit code, with paths and account data removed.
2. Open the EOS Overlay panel in Settings and compare what it says.

expected: the command succeeds, and the panel's installed state, version and enabled state agree with what the command prints.
result: pass — on the second 0.16.0 draft (`ea01647234`, 2026-12-25): `eos-overlay info --prefix <prefix>` exits 0 and prints Installed version `1.3.8`, Installed path, Overlay enabled (No before the switch, Yes after it), Enabled Overlay path and `No enabled Vulkan layers`. The user was asked to compare the panel and named no difference, but did not report its text.
rule: triage
source: 91.2-CONTEXT.md D-54

### 85. Real Epic output is read correctly

steps:

1. Install a small Epic game, watch the progress, then run Verify and Repair on it and uninstall it.
2. Claude reads the Epic runner log in the `runners` folder beside `gamelib.log`.

log: paste only command names, exit codes and redacted lines; no token, account id or e-mail address.

expected: size, progress and speed show sensible numbers during the download, and each action ends as done with no error in the Epic log.
result: pass — on the second 0.16.0 draft (`ea01647234`, 2026-12-25): Our Free World Demo: verify and repair, uninstall and install each ended as finished, progress ran from 0 % to the end with plausible sizes and speeds (7 to 14 MB/s), and the log holds no Epic error for these actions.
rule: triage
source: 91-CONTEXT.md D-05

### 86. Real GOG output is read correctly

steps:

1. Install a small GOG game, play it, then uninstall it. Claude reads the GOG runner log.

log: paste only command names, exit codes and redacted lines; no token, account id or e-mail address.

expected: progress shows sensible numbers, the game starts, and uninstall removes it with no error in the GOG log.
result: pass — on the second 0.16.0 draft (`ea01647234`, 2026-12-25): Warbreeds (GOG, Windows) installed (progress 0 to 100 %, 135 MB), started under Proton and was uninstalled; the GOG log holds no error. The uninstall kept its 12 KB `DATA/Saves` folder on purpose (`Kept 1 save folder(s)`). The percentage stood still at 21 % and 36 % for some seconds while the downloaded size kept rising. Seen beside it: todo `2026-12-25-gog-user-name-and-id-are-written-to-the-log.md`.
rule: triage
source: 92-CONTEXT.md D-15

### 87. Real Amazon output is read correctly

steps:

1. Install a small Amazon game, play it, then uninstall it. Claude reads the Amazon runner log.

log: paste only command names, exit codes and redacted lines; no token, account id or e-mail address.

expected: progress shows sensible numbers, the game starts, and uninstall removes it with no error in the Amazon log.
result: pass — 2026-12-27, same build and game. Progress showed sensible numbers to the end, the game reached its menu under Proton (14:40:45 to 14:41:52, 1 minute recorded), and uninstall removed the record, the files, the desktop shortcut and the prefix with no error in the log. One 312 KB cache file the game had written itself stayed in its folder.
rule: triage
todo: 2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md
source: 92-CONTEXT.md D-15

### 88. The tests build and pass on Linux

steps:

1. This needs a checkout of the released code and the developer tools. Claude gives the commands for the Rust and the
   TypeScript tests and reads the summary lines.

expected: both sets of tests build and finish with no failure.
result: issue (2026-12-25, tag v0.16.0). Both sets build. TypeScript: 13149 passed, 0 failed, 214 skipped (656 suites
  passed, 9 skipped). Rust workspace: 11599 passed, 3 failed, 12 ignored. The three failures are the tests' own: they expect
  file modes made under umask 022, and this machine uses 002. The same three test files pass under umask 022 (checked on the same
  build; the rest of the workspace was not run again under 022). No wrong behaviour of GameLib was seen. Todo
  2026-12-25-three-rust-tests-fail-under-umask-002.md.
rule: if to hand
todo: 2026-12-25-three-rust-tests-fail-under-umask-002.md
source: 2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md; 98.2-VERIFICATION.md human item 10

### 89. A normal start shows no Snap warning

steps:

1. Start the AppImage and wait one minute.

expected: no box says that GameLib is running as a Snap.
result: pass — no Snap box was reported in any of the 0.16.0 starts of this sitting, one of them left alone for a minute (item 66), and the log names no Snap.
rule: triage
source: 2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md; 98.4-UAT.md test 18

### 90. A start from a Snap shows the Snap warning once

steps:

1. Start GameLib from a Snap package, if one can be had, then close it and reply done.
2. Start it from the Snap again.

expected: each start shows the Snap warning exactly once.
result: skipped — not run: needs a GameLib Snap package, and none is to hand.
rule: if to hand
todo: 2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md
source: 2026-12-21-phase-99-linux-checks-carried-from-the-98-family.md; 98.4-UAT.md test 18

### 91. Update to 0.16.1: the box appears and "Not now" changes nothing

steps:

1. 0.16.0 is at its fixed place and closed, and 0.16.1 is published. Start the AppImage and wait about 15 seconds after the
   window is ready.
2. Read the box out, then press "Not now".
3. Check the version in Settings, System Information, and look at the Download Manager.
4. Close GameLib, then reply done.

log: `updater: 0.16.1 offered`.

expected: a box says that version 0.16.1 is available, with the buttons "Not now" and "Install"; after "Not now" GameLib is still 0.16.0 and nothing was downloaded or changed.
result: pass — on 2026-12-27 the published 0.16.0 AppImage (digest equal to the release asset) showed the update box; after "Not now" System Information still showed 0.16.0 (operator). Log `(10:18:16) updater: 0.16.1 offered`, no download line, all five stores healthy, `exit finished in 564 ms`. Checked by Claude: the AppImage file, `config.json`, `store/config.json` and the download list are unchanged. Log kept as `GameLib-gate-99/logs/l91-gamelib.log`.
rule: must pass
source: 99-CONTEXT.md D-02, D-09

### 92. Update to 0.16.1: closing GameLib right after "Install" leaves a working app

steps:

1. Start GameLib and wait for the box.
2. Press "Install" and close GameLib at once, then reply done.
3. Start GameLib again. When the box comes, press "Not now", close GameLib, then reply done.
4. If the update was faster than you and 0.16.1 came up, that is not a failure: put the 0.16.0 file back at the same place and
   try this item once more.

expected: the next start is a 0.16.0 that works as before, with the same stores signed in, and it offers 0.16.1 again.
result: pass — "Install" then close at once: `(10:20:32) quit (window close): started`, `updater: the download failed`, `exit finished in 475 ms`; the AppImage stayed the 0.16.0 file, unchanged, with no partial file beside it. The next start was a working 0.16.0 with all five stores healthy, and it offered 0.16.1 again (`10:21:18`); "Not now" pressed. Settings and download list unchanged. Logs `l92-run1-gamelib.log`, `l92-run2-gamelib.log`.
rule: must pass
source: 99-CONTEXT.md D-02

### 93. Update to 0.16.1: the new version is installed and running

steps:

1. Start GameLib, wait for the box and press "Not now".
2. Start the download of a large Epic, GOG or Amazon game (not Steam: a Steam download waits for you after a restart).
3. While it runs, close GameLib and answer Yes to the question about the download, then reply done.
4. Start GameLib again and touch nothing: the download goes on by itself, then the box comes.
5. Press "Install". GameLib first fetches the update, then asks about the running download. Answer Yes and wait.
6. Check the version, the signed-in stores (sync only on Humble, reveal nothing), the five settings, the library and the
   Download Manager. Check that the file at the old place is the new version and still executable, and repeat item 65.
7. Close GameLib (answer Yes if it asks about the download), then reply done.

log: in the order `updater: 0.16.1 offered`, the download going on before it, and the question about the download only after
the package was fetched.

expected: GameLib downloads the update, asks about the running download, and after Yes closes and comes back as 0.16.1 from the same file, with the same stores signed in, the same settings, library and Completed list, and the game still in the download list.
result: pass — the running download was Alan Wake (GOG). Closed with Yes on 0.16.0: `stays in the download queue`. Next 0.16.0 start: the download went on by itself at 10:24:12, then `updater: 0.16.1 offered` at 10:24:24; after "Install" the question about the download came only after the update was fetched (operator; the log does not show the fetch), Yes, `exit finished in 390 ms` at 10:25:34, and GameLib came back by itself as 0.16.1. Checked by Claude: the file at the old path is the published 0.16.1 (digest equal to the release asset) and executable; all five stores healthy; `config.json` and `store/config.json` identical to a copy taken before; the same 6 Completed entries; Alan Wake still queued and going on by itself at 10:25:40; no `node` and no `gamelib-sidecar` (item 65 repeated). The operator found library, settings and Download Manager right. Issue: until the next normal start the relaunched GameLib hands the old AppImage's library paths to the programs it starts (a `.tar.xz` does not unpack with them), and the old AppImage process stays; both the old process and its mount were gone after GameLib was closed. Todo `2026-12-27-relaunch-after-linux-self-update-keeps-the-old-appimage-environment.md`. Logs `l93-run1-gamelib.log`, `l93-run2-gamelib.log`, `l93-run3-gamelib.log`.
rule: must pass
source: 99-CONTEXT.md D-02, D-03; 2026-12-17-phase-99-finished-list-survives-an-upgrade.md

### 94. Update to 0.16.1: a second start shows no box

steps:

1. Start the updated GameLib and wait one minute.

log: `updater: up to date`.

expected: no update box appears and GameLib is still 0.16.1.
result: pass — the second start of the updated GameLib showed no box (operator); log `(10:28:55) updater: up to date`, 17 s after the start, and the AppImage is still the published 0.16.1. The stale library paths of item 93 were gone after this normal start. Log `l94-l95-gamelib.log`.
rule: must pass
source: 99-CONTEXT.md D-02

### 95. Update to 0.16.1: a gamelib link opens the running copy

steps:

1. Leave the updated GameLib open.
2. Claude writes out the line `xdg-open 'gamelib://launch?appName=<installed game>&runner=<store>'`; run it.
3. Stop the game.

expected: the GameLib that is already open takes the link and starts the game, and no second GameLib appears.
result: pass — `xdg-open` with `gamelib://launch?appName=gZD9DKJMF9X2m4eA3zrrDC&runner=sideload` (the sideloaded entry "clock test", xclock) was taken by the open 0.16.1 (`(10:29:19) link (second instance): started, cold=false`), which launched it; the clock opened and there was one GameLib only. Log `l94-l95-gamelib.log`.
rule: must pass
source: 99-CONTEXT.md D-02

## Sitting R: the review fixes (after 0.16.1)

Added 2026-12-27 from 99-VERIFICATION.md. The review fixes (`5a7914d76a` to `b08e7d8e4a`) are on `main` and in no release. Items 96 and 97
need no release: the test build calls itself 0.7.9, so it is offered the published 0.16.1. Items 98 and 99 need the next release.

### 96. Review fixes, Mac: a test build from main updates itself, and refuses when it should

steps:

1. Claude builds the test app from `main` as version 0.7.9, the way 99-UPDATE-REHEARSAL.md describes, with its own empty home folder.
2. Start it and press "Install".
3. Start a fresh copy from a disk image.
4. Start a fresh copy, begin a Wine version download, then press "Install".

expected: step 2 shows a notice that the update is downloading and GameLib comes back as 0.16.1; step 3 offers no update and the log says `cannot update in place`; step 4 asks before the Wine download is cut off.
result: pass — on 2026-12-31 with a debug build of `bbe739394a` as version 0.7.9 and its own home folder. Step 2: `updater: 0.16.1 offered`, "Install", the macOS notification log shows a GameLib banner presented at 09:17:50, and the app came back by itself as 0.16.1 (`codesign --verify --deep --strict` and `spctl` accept it, notarized). Step 3, from a read-only disk image: `updater: skipped (cannot update in place)`. Step 4: Game-Porting-Toolkit-latest was downloading when "Install" was pressed; GameLib asked, the operator kept it running, the download went on and finished (`09:22:16`), and the app stayed a whole 0.7.9. Not covered: answering Yes to that question.
rule: before the next release
source: 99-VERIFICATION.md, 99-REVIEW-FIX.md WR-01 to WR-04

### 97. Review fixes, Linux: a test AppImage from main updates itself

steps:

1. Build the test AppImage from `main` as version 0.7.9 on the Linux machine, Fedora if there is one.
2. Start it with an empty home folder and press "Install".

expected: 0.16.1 is offered, downloads over a normal secure connection and starts, and the AppImage that was started is the file that was replaced.
result: pass — on 2026-12-31 on Pop!_OS 24.04 (not Fedora) with an AppImage of `383307a526` built there as version 0.7.9, with an empty home folder, its own session bus and its own nested X display; Claude pressed the button. `(10:24:02) updater: 0.16.1 offered`; after "Install" the "Downloading update" notification was sent at 10:24:41, `exit finished in 2 ms`, and GameLib came back by itself at 10:25:04 as 0.16.1, then `(10:25:21) updater: up to date`. The file that was started is the file that was replaced: same path, executable, digest equal to the release asset (`4039a29b8b30…`), nothing left beside it. The download used port 443 only; the relaunched process had inherited `SSL_CERT_FILE` and `SSL_CERT_DIR` with GameLib's own marker (WR-05). CR-01 the other way round: the plain build of the same commit, started with the `APPIMAGE` and `APPDIR` of another program, logged `updater: skipped (cannot update in place)` and left that file unchanged. The operator's real GameLib folders did not change. Not covered: Fedora's certificate paths, a game's TLS, and an update with stores signed in or work running.
rule: before the next release
source: 99-VERIFICATION.md, 99-REVIEW-FIX.md CR-01 and WR-05

### 98. Next release: the package checks leave their marks and the update feed accepts them

steps:

1. When the draft is built, look at its files. Claude does this with `gh`.
2. Publish it and let `promote-updater-feed` run.

expected: the draft holds three `checks-passed-<platform>.txt` files, its title does not say "DO NOT PUBLISH", and `promote-updater-feed` succeeds.
result: pending
rule: at the next release
source: 99-VERIFICATION.md, 99-REVIEW-FIX.md WR-06

### 99. Next release, Mac: starting GameLib with a link checks for no update

steps:

1. Install the new release on the Mac and close it.
2. Open a `gamelib://` link.

expected: GameLib starts and follows the link, shows no update box, and the log says the update check was skipped.
result: pending
rule: at the next release
source: 99-VERIFICATION.md, 99-REVIEW-FIX.md CR-02, PRIVACY.md

## Already done

Checks handed to Phase 99 that were closed before this file was written.

| Check | Closed by | What it did not cover |
|---|---|---|
| Windows host check of the Epic install, update, move and overlay paths (91.2 D-44) | 91-UAT test 5, pass 2026-12-08, Windows 11, legendary 0.21.0 | It ran through `gamelib-legendary-cli`, not through the app. Items 37 and 44 run the move and the overlay in the app |
| GOG Windows permission prompt (92 D-15) | `completed/2026-11-20-gog-windows-elevation-live-check.md`, status CLOSED: 4 of 5 pass on 2026-11-27, the saves failure fixed by quick 261127-v8b and re-checked the same night | It ran on the TypeScript setup, before the Rust port. Item 47 counts the prompts again |
| Signature check of the EA and Ubisoft installers, the code itself (91.2 D-54) | quick task 261220-gst | The Windows arm has never run: items 50 and 51 |
| Humble hidden window and Mac shortcuts on macOS (94 D-11, macOS half) | 94-VALIDATION "Live gate (94-32)" | Windows and Linux: items 34 to 36, 42, 80 and 81 |

## Coverage

Every source of a handed-over check, and where it went. The research rows are the 19 rows of 99-RESEARCH.md, "Live checks
handed to Phase 99".

| Source | Items |
|---|---|
| Research row 1: update test, package inspection, signature | 8, 9, 10, 13 to 17, 26, 28, 53 to 57, 65, 66, 91 to 95 |
| Research row 2: finished list and queue survive the upgrade | 6, 15, 24, 55, 63, 93 |
| Research row 3: move refusal, DLC move | 11, 12 |
| Research row 4: credential upgrade | 3, 4, 21, 22, 60, 61 |
| Research row 5: real title through the Rust funnel | 29, 30, 31, 67, 68, 69 |
| Research row 6: Windows game re-adopted after a force end | 32 |
| Research row 7: launcher-style title | 33 |
| Research row 8: gamescope, umu, MangoHud, GameMode | 72, 73, 74 |
| Research row 9: Wine or Proton launch and re-adoption | 71 |
| Research row 10: Windows checks of the 98 family | 34 to 40, 52 |
| Research row 11: Linux checks of the 98 family | 88, 89, 90 |
| Research row 12: Wine Manager and runtime downloads | 75, 76 |
| Research row 13: ProtonDB, Steam Deck, anti-cheat, artwork paths | 41, 77, 78 |
| Research row 14: Epic overlay in a game, real Epic output | 44, 46, 82, 85 |
| Research row 15: `eos-overlay info`, declined prefix | 45, 83, 84 |
| Research row 16: real GOG and Amazon output, GOG permission prompt | 47, 48, 86, 87; Already done |
| Research row 17: shortcuts, Humble hidden window | 34 to 36, 42, 80, 81; Already done (macOS) |
| Research row 18: real-title checks of 89 and 90 | 43, 79 |
| Research row 19: signature test, EA or Ubisoft install | 50, 51 |
| 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-windows | 29 to 33 |
| 2026-11-27-phase-99-real-title-launches-through-the-rust-funnel-on-linux | 67 to 74 |
| 2026-12-21-phase-99-windows-checks-carried-from-the-98-family | 34 to 40, 52 |
| 2026-12-21-phase-99-linux-checks-carried-from-the-98-family | 88, 89, 90 |
| 2026-12-11-live-check-move-over-a-folder-holding-another-stores-install | 11, 12 |
| 2026-12-17-phase-99-finished-list-survives-an-upgrade | 6, 15, 24, 55, 63, 93 |
| 2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked | 50, 51; Already done (the code) |
| 99-20-PLAN.md, installing 0.16.0 twice | 96 |
| 85-CONTEXT D-10 | 19, 21, 22, 58, 60, 61 (macOS: 3, 4) |
| 86-CONTEXT D-16 and D-30 | 41, 77, 78 |
| 87-CONTEXT D-13 | 75, 76 |
| 89-CONTEXT D-23 | 43, 79 |
| 90-CONTEXT D-21 | 43, 79 |
| 91-CONTEXT D-05 | 44, 46, 82, 85 |
| 91-CONTEXT D-06 | 44, 82 |
| 91.2-CONTEXT D-44 | Already done |
| 91.2-CONTEXT D-54 | 45, 50, 51, 83, 84 |
| 92-CONTEXT D-15 | 47, 48, 86, 87; Already done |
| 94-CONTEXT D-11 | 34, 42, 80, 81; Already done (macOS) |
| 2026-12-12-gog-v1-setup-passes-the-language-as-productid (names Phase 99's live check) | 49 |
| 2026-12-19-library-empty-after-sign-in-reproduce-on-signed-build (operator's choice) | 18 |
