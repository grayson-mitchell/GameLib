---
created: 2026-12-30
title: "Bridged games have no Steam Cloud: every ISteamRemoteStorage call is a stub"
area: steambridge
severity: major
platform: macos
ready: code
files:
  - meta/sdk/isteamremotestorage016.manifest.json
  - meta/sdk/wire-policy.json
  - meta/gen_vtables.ts
  - native/steam-bridge/helper/bridge_helper.c
---

## Problem

All six `ISteamRemoteStorage` versions the bridge has a manifest for (005, 008, 010 on x86; 012, 013, 016 on x64) are stubs with
no wired method. A bridged game that keeps its saves in Steam Cloud through this API neither sees existing cloud saves nor
uploads new ones, and nothing tells the user.

Seen live 2026-12-30 in Portal (400, x86): it asked for `STEAMREMOTESTORAGE_INTERFACE_VERSION016`, which x86 answers with a null
object, and called `FileExists`, `GetFileSize`, `BeginFileWriteBatch`, `GetQuota` and `EndFileWriteBatch`, all stubs.

## To settle first

- What a wrong answer costs: a half-wired set could overwrite or delete a good cloud save. Decide the read, write, delete and
  conflict behaviour before wiring any write.
- Games that use Steam's folder-based Auto-Cloud instead of this API are a separate case, not looked at.
- x86 has no served 016; it needs one, not only the x64 wiring.

## Settled 2026-12-30 (spike 099)

- Steam runs the exit upload for a bridged game but never the launch download, so wiring the calls alone could overwrite
  a cloud file the game never saw. `IClientRemoteStorage::SynchronizeApp(app, Down)` does the download on request.
- Reads and writes are allowed only after that launch's download finishes and the state reads synchronized.
- On a failed download or a conflict the game still starts, with cloud reported as off and a notice in GameLib. GameLib
  never resolves a conflict.
- Auto-Cloud is out of scope here. 18 of Portal's 19 cloud files are Auto-Cloud, and Steam downloads them into its own
  `steamapps/common/Portal`, not the bridge install.

## Done when

A bridged game reads a save made elsewhere, writes one back, and the other machine gets it. Or, if it is not built, the game page
says that cloud saves are off.
