---
created: 2027-01-01
title: "A refused uninstall shows Play while the game still runs"
area: steam-uninstall
severity: minor
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-steaminstall/src/uninstall.rs
  - src-tauri/crates/gamelib-steaminstall/src/delete.rs
---

## Problem

Seen on macOS in live check E16. LIMBO was running and shown as Playing. A direct `window.api.uninstall` call was refused, rightly, with "LIMBO is
running. Quit it, then uninstall again.". The main button then read Play instead of Stop, and still did after the page was looked at again, until
the game ended. So the game could not be stopped from GameLib.

`refuse_running` sends `done` for the game (`send_done`), which clears its Playing status as well as the uninstall's own.

Not reachable in normal use: the game page's Uninstall button and the library card's menu entry are off while GameLib shows the game as playing.

## Solution

After a refusal because the game runs, put back the status the game had instead of sending `done`.

## Done 2027-01-02 (`b3cd04b007`)

Quick task 270102-hiz. No status is put back: a refused or failed uninstall of a game shown as playing now sends no `done`, from the install
crate or from the uninstall flow. Tested with fakes; live check E16 (`node uninstall.mjs refuse`, spike 100) still has to be run again on macOS.
