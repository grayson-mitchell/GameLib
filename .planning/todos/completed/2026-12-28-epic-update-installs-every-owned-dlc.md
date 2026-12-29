---
created: 2026-12-28
title: "An Epic update also installs every DLC the account owns, also ones the user never installed"
area: downloads
severity: medium
platform: any
ready: code
files:
  - src-tauri/crates/gamelib-legendary/src/game/update.rs
  - src-tauri/crates/gamelib-legendary/src/game/install.rs
resolved: 2026-12-29
resolution: "The update passes --skip-dlcs, then updates each installed DLC by its own app name (found by the base game its metadata names). A DLC that fails puts back only its own record and the update answers failed, with Retry. Not run live."
---

## Problem

GameLib runs `legendary update <app> -y --skip-sdl`. In legendary 0.21.0 `update` is the install command (`cli.py`, `install_game`),
which after the game installs every owned DLC unless `--skip-dlcs` is given; `-y` answers its question with yes. The install always
passes `--skip-dlcs` (`install.rs`); the update never does. Read in the source by the reviewer of quick
261228-8i2, not reproduced live.

- An update can download DLC the user left out at install time.
- Since 261228-8i2 a DLC that fails in such a run also puts the game's own record back to the old version.

## Solution

Pass `--skip-dlcs` to the update, and update the DLC that is installed by its own app name. Decide first what the record of an
installed DLC needs (see `2026-12-23-epic-dlc-record-keeps-the-old-path-after-a-move.md`). Add a test of the arguments and one of a
failing DLC.
