---
created: 2026-12-29
title: Live checks of the sign-in, small UI, quit, Steam library, shortcut, connection and failed-download fixes (batch 261229-c3d)
area: testing
severity: medium
platform: any
ready: live-gate
files:
  - .planning/quick-batches/261229-c3d/BATCH.json
merged_into: .planning/LIVE-CHECKS.md
---

> **Merged 2026-12-31, not finished.** The checks still open here moved to `.planning/LIVE-CHECKS.md`, which holds their results.
> This file keeps the background and the full steps.

## Problem

The fixes are merged and pass the automated tests on a Mac. None has run in the app, and nothing has been run on Windows or Linux.
The full steps are under "Live checks" in the seven summaries in `.planning/quick/261229-c3e-*` to `261229-c3k-*`; this is the list to tick off.

## Windows

- [ ] The language list shows names only, on the sign-in screen and in Settings (c3e)
- [ ] Epic shows one tile; sign out and in again. Ordinary Humble sign-in works (c3e 1, 4)
- [ ] GOG version: pin an older one, restart, still pinned; unpin updates to the newest; Modify only shows language and DLC (c3f 1 to 5)
- [ ] Quit during a move and during an uninstall: one box says so; No goes on, Yes closes with no "move failed" flash (c3g 1, 2)
- [ ] Quit while a link-started GOG game runs: no "couldn't start" box (c3g 4)
- [ ] `powercfg /requests` lists GameLib under DISPLAY only while a game runs (c3g)
- [ ] Uninstall a Steam game: the badge goes within seconds, and within a minute when accepted late (c3h 3, 4, 5)
- [ ] Balrum's shortcuts show its icon; Bloody Hell keeps its own (c3i 1)
- [ ] `legendary.log` and `nile.log` are written again and hold no name, id or tool output (c3i 2 to 5)
- [ ] A normal start has `pics=ok` in `gamelib.log` (c3j)
- [ ] A GOG install that fills the disk reads "(Failed)" and Retry keeps its choices (c3k)
- [ ] After a store page: tray Show, starting GameLib a second time, and a sign-in window over the main window (fx4)

## macOS

- [ ] Epic tile, language flags, Humble Reconnect and Logout, Humble sign-in, Amazon without its token file (c3e 1 to 5)
- [ ] GOG version row, Modify, narrow window, and the Wine prefix help link (c3f 1 to 6)
- [ ] Quit during a move, an uninstall, a link-started game, and a bridge game with a download (c3g 1 to 5)
- [ ] `pmset -g assertions` shows one display block with one and with two games, none after (c3g 6)
- [ ] Uninstall a large game in Steam: the badge goes by itself; note whether the log names it after `uninstalling:` (c3h 1, 2)
- [ ] A 32-bit Mac game still offers its Windows version once (c3h 6)
- [ ] The runner logs, and an Epic launch without game output in them (c3i)
- [ ] Steam sign-in and Refresh; one start with the network off for 15 s (c3j)
- [ ] Failed, canceled, paused and quit downloads for GOG, Epic and Amazon; both buttons in a light and a dark theme (c3k)
- [ ] Open a store page, go back to the Library, close GameLib to the tray: tray Show, a click on the tray icon and tray About each bring it back (fx4)
- [ ] After a store page: a sign-in window still opens over the main window and gives the focus back (fx4)
- [ ] A GOG game on a beta channel: Disabled and Apply takes it to the normal version, and it stays there after an update (fx4)
- [ ] Update an Epic game with an installed DLC: the DLC is updated and no other DLC is downloaded (fx4)

## Linux

- [ ] Flags in the language list; Epic tile; Humble sign-in (c3e)
- [ ] A native Linux GOG game has no Change version… button unless it is pinned, and a pinned one can be unpinned; Wine prefix help link (c3f)
- [ ] Quit during a move and with a link-started game; `systemd-inhibit --list` with one and two games (c3g)
- [ ] Steam uninstall badge, as on Windows (c3h 3, 4, 5)
- [ ] The runner logs, a normal start with `pics=ok`, and a failed native GOG download (c3i, c3j, c3k)
- [ ] Update a native Linux GOG game: it updates and its files are there; with the network off it fails and its files are there (fx4)

## When it happens

- [ ] A game leaves the Steam account: Refresh drops its tile and stored details; a chosen route keeps its entry (c3h 7)
- [ ] Humble blocks the sign-in again: the refused message shows; note the time and the rule id (c3e 6)
