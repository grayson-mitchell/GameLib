---
created: 2027-01-02
title: "GOG: the first Verify calls files damaged that the game's own setup changed"
area: gog
severity: minor
platform: windows
ready: code
files:
  - meta/gogdl/resume-downloads.patch
  - src-tauri/crates/gamelib-gog/src/game/repair.rs
---

## Problem

Seen on 2027-01-02 in live check C11 with Alan Wake (1207659037, build 58459452021155541). The game was installed and never started, and the first
Verify said "Repaired 2 damaged files". Nothing was damaged: GOG's setup, which GameLib runs after the download, rewrites two files that are also in
the game's depot:

- `unins000.dat`, the data of the uninstaller
- `Launch Alan Wake.lnk`, a shortcut in the game's folder

`gogdl repair` puts back the ones from the depot. Those name `D:\Games\GOG_games\Alan Wake`, a folder of the PC GOG packed the game on, so the shortcut no
longer starts the game. The next Verify is clean.

- The uninstall after it still removed the folder, the Start menu entries and both registry keys. That `D:` folder did not exist. What the uninstaller
  does where it does exist was not tried: its data names files in it to be removed.
- Balrum has no such files: its first Verify was clean.

Evidence: `.planning/spikes/100-debug-driver-display-awake/resume-file-windows-gog.jsonl`.

## Solution

Not decided. The gogdl GameLib ships is its own patched build, so its repair can leave such files alone: after a setup has run, an existing `unins000.*`
and a `.lnk` at the top of the game's folder are right as they are. One that is missing should still come back. Running the setup again after a repair would
also put them right, but asks for permission each time.

## Update 2027-01-02 (quick 270102-t41)

Fixed in the patched gogdl `1.4.1-gamelib.2` (2ff66e2251). Published, pinned (3408965492), and live check H11 passed.
