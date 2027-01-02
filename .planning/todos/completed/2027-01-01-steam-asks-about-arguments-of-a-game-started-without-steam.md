---
created: 2027-01-01
title: "Steam asks about the arguments of a game started without Steam, and then ignores its next starts"
area: steamlaunch
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steamlaunch/src/direct.rs
  - src-tauri/crates/gamelib-steamlaunch/src/user_args.rs
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs
---

## Problem

Seen on macOS with Machinarium (40700), live check F12, Steam running. With Launch without Steam on and a launch argument set, GameLib
starts the game and the argument reaches it. The game then asks Steam itself to run it, with the same arguments: Steam's `console_log.txt`
has `steam://run/40700//%27-gamelib-check%27`, then `LaunchApp waiting for user response to ShowGameArgs`. Steam shows "Launch Game with
custom arguments" behind the game.

While that question is unanswered Steam ignores every later start of the game. Two Plays through Steam, 2 and 4 minutes later, were logged
by Steam as `ExecuteSteamURL` and led to nothing. GameLib showed Launching for 90 s and then "Machinarium doesn't seem to have started. Check
Steam for a message, then press Play again.", which is true.

Without an argument Steam asks nothing. Avernum 5 in its bridge bottle got its argument with and without Steam, and no question was seen.

## Solution

To decide. The question belongs to Steam and GameLib cannot answer it. Options: say so beside the arguments field when Launch without Steam is
on and the verdict's warning is `steam-api`; or tell the user when Steam's log shows `ShowGameArgs` for a game GameLib started itself.
Not known: whether Windows and Linux do the same.

## Done 2027-01-02 (`c57781a1c0`)

Quick 270102-idd: a note under the launch arguments says so before the game is started. Steam still asks. Live check F21 in
`LIVE-CHECKS.md` is owed.
