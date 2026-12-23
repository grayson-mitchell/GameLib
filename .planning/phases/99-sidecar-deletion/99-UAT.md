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
updated: 2026-12-23T00:00:00Z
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
result: pending
rule: must pass
source: 99-CONTEXT.md D-01; 2026-12-17-phase-99-finished-list-survives-an-upgrade.md

### 2. Install the 0.16.0 draft over 0.15.6

steps:

1. Download the 0.16.0 disk image from its draft release. Do not uninstall 0.15.6.
2. Drag GameLib into Applications, choose Replace, then open it. A box saying the app was downloaded from the internet is
   normal.
3. Open Settings, then System Information, and read the version.

expected: the old app is replaced without any extra step, the new one starts and shows its library, and System Information shows GameLib 0.16.0.
result: pending
rule: must pass
source: 99-CONTEXT.md D-01

### 3. No Keychain box on the first start of 0.16.0

steps:

1. From the first start on, watch for any box that asks for your password or for access to the Keychain. If one appears, say
   what it says before you press anything.
2. Open each store's library, press Refresh, open Humble Keys and press "Sync now" (reveal nothing), and open the Settings
   page that holds the SteamGridDB and IsThereAnyDeal keys.

expected: macOS never asks for your password or for Keychain access, neither at the start nor during any of these actions.
result: pending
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
result: pending
rule: must pass
source: 99-CONTEXT.md D-01; 99-RESEARCH.md "Credential and settings carry-over"

### 5. Settings and library are unchanged

steps:

1. Open Settings and compare the five values with the ones noted in item 1.
2. Look through the library and compare the installed games with the noted ones.

expected: all five settings have the noted values, every store lists its games, and the same games are marked installed.
result: pending
rule: must pass
source: 99-CONTEXT.md D-01

### 6. The finished list and the queue are the same

steps:

1. Open the Download Manager.
2. Compare Completed and the waiting entry with the list noted in item 1.

expected: the Completed entries and the waiting download look exactly as noted before the install.
result: pending
rule: must pass
source: 2026-12-17-phase-99-finished-list-survives-an-upgrade.md

### 7. A running download goes on by itself after a restart

steps:

1. Start the download of a large Epic, GOG or Amazon game (not Steam) and do not pause it.
2. While it runs, close GameLib with Cmd+Q. When it asks about the download, answer Yes, then reply done.
3. Start GameLib again and touch nothing for one minute.
4. Afterwards remove the download from the queue, or let it finish, before the next item.

expected: within about half a minute, with no click at all, the download is running again from where it left off.
result: pending
rule: triage
source: 99-CONTEXT.md D-02 (item 15 can only be done if this works)

### 8. No Node and no sidecar while GameLib runs

steps:

1. With GameLib open, Claude lists the processes GameLib started.
2. Claude looks inside the installed app for a sidecar or Node program.

log: a `gamelib-shell` child is the clean-up helper and is expected. Node programs of other tools on the Mac do not count;
only processes GameLib started do.

expected: no process started by GameLib is called `node` or `gamelib-sidecar`, and the installed app holds neither program.
result: pending
rule: must pass
source: 99-CONTEXT.md D-07; 99-RESEARCH.md live check row 1

### 9. The installed app is signed, notarized and stapled

steps:

1. Claude runs, on the installed app:
   `codesign --verify --deep --strict --verbose=2 /Applications/GameLib.app`,
   `spctl --assess --type execute --verbose=4 /Applications/GameLib.app` and
   `xcrun stapler validate /Applications/GameLib.app`.

expected: all three accept the app: the signature is valid, macOS names it a notarized Developer ID app, and the stapled notarization ticket validates.
result: pending
rule: must pass
source: 99-RESEARCH.md live check row 1

### 10. A start against today's feed offers no update

steps:

1. Check that "Check for GameLib Updates on Startup" is on.
2. Close GameLib with Cmd+Q, then reply done.
3. Start it again and wait one minute.

log: `updater: up to date`.

expected: no update box appears, and GameLib's log says it is up to date.
result: pending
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
result: pending
rule: triage
source: 2026-12-11-live-check-move-over-a-folder-holding-another-stores-install.md

### 12. A game with an installed DLC can still be moved

steps:

1. Pick a disposable Epic game that has a DLC installed.
2. On its page, open the Install tab, press "Move…" and pick an empty folder.

expected: the move is not refused, and the game and its DLC are in the new folder and start from there.
result: pending
rule: if to hand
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
result: pending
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
result: pending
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
result: pending
rule: must pass
source: 99-CONTEXT.md D-02, D-03; 2026-12-17-phase-99-finished-list-survives-an-upgrade.md

### 16. Update to 0.16.1: a second start shows no box

steps:

1. Start the updated GameLib and wait one minute.

log: `updater: up to date`.

expected: no update box appears and GameLib is still 0.16.1.
result: pending
rule: must pass
source: 99-CONTEXT.md D-02

### 17. Update to 0.16.1: a gamelib link opens the running copy

steps:

1. Leave the updated GameLib open.
2. Claude writes out the line `open 'gamelib://launch?appName=<installed game>&runner=<store>'` with a real game; run it.
3. If another copy of GameLib opens, say which one: the Mac may have several copies that claim these links.
4. Stop the game.

expected: the GameLib that is already open takes the link and starts the game, and no second GameLib appears.
result: pending
rule: must pass
source: 99-CONTEXT.md D-02

### 18. Games show right after signing back in to GOG and Amazon

steps:

1. Run this only if you said yes to it when Phase 99 asked about this bug; otherwise it is recorded as skipped.
2. Sign out of GOG and sign in again, then look at the library without restarting. Do the same for Amazon.

log: if games are missing, Claude reads the trace lines with the guide "How to read a failing run" in
`.planning/debug/library-empty-after-sign-in.md`, and copies the log before GameLib is started again.

expected: after each sign-in the store's games appear without restarting GameLib.
result: pending
rule: extra
source: 2026-12-19-library-empty-after-sign-in-reproduce-on-signed-build.md
