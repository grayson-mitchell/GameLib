---
created: 2026-12-02T04:20:00.000Z
title: "An EA or Ubisoft install records the title as installed whatever the installer did: any exit code but 3, and on a host that runs no installer at all"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts:709-796 (installEA, installUbisoft)
  - src-tauri/crates/gamelib-legendary/src/game/install.rs (install_launcher, copied as recorded)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/flows--install--ea-windows-installer-failing-still-adds-the-game.json
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/flows--install--ea-mac-runs-no-installer-and-adds-the-game.json
severity: medium
platform: any
ready: code
---

## Problem

Recorded by the 91-09 flows golden (D-20 candidate 8), copied by 91-14. After the installer download, Windows runs the installer and only an exit code of 3 is an abort: code 1 (a failed install) still calls `addInstalledGame`, so `third-party-installed.json` lists a launcher that is not installed. On macOS and Linux no installer runs at all and the title is recorded anyway, with the status `done`. A run the OS ended with no exit code (a signal, a timeout) also falls through to the record.

## Solution

Not part of the port. Decide what each exit code means (the EA and Ubisoft installers document few), and whether a host with no installer should record the title or answer an error. Change it in one deliberate step that updates the goldens.
