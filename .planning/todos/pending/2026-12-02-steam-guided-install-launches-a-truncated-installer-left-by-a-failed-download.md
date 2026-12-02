---
created: 2026-12-02T05:40:00.000Z
title: "Steam guided client install: any file at the payload path is trusted and launched, so a truncated installer from a failed download is opened next time"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs (ClientSetup::start_guided_client_install, the already-downloaded skip)
  - src/backend/storeManagers/steam/clientSetup.ts (startGuidedClientInstall: the TS original)
severity: medium
platform: any
ready: code
---

## Problem

`start_guided_client_install` skips the download when `<steam_store>/redist/steam.dmg` (or `SteamSetup.exe`) already
exists, and launches it. A download that failed part-way leaves a partial file at that path and nothing cleans it up,
so the next attempt opens the truncated installer: `open` of a corrupt dmg, or an elevated run of a corrupt exe.

Recorded by the 90-06 oracle (`client_setup--guided-darwin-already-downloaded`,
`client_setup--guided-win32-already-downloaded`, and the failure cases leave nothing cleaned up) and copied as
recorded by 90-09 (D-18): the port must not change behaviour inside a golden diff.

## If it ever matters

Have the shell's `SpawnPort::download` (90-14) write to `<dest>.part` and rename on success, and delete the partial
on error; the crate's existence check then only ever sees a complete file. No golden changes, because the port is the
only thing that writes the file.
