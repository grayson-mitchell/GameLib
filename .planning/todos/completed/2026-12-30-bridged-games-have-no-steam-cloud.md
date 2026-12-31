---
created: 2026-12-30
title: "Bridged games have no Steam Cloud: every ISteamRemoteStorage call is a stub"
area: steambridge
severity: major
platform: macos
ready: live-gate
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

## Built 2026-12-31 (quick 261230-vn4), live test owed

- The helper asks Steam to download before every bridged launch and turns cloud on only after Steam posts its own
  "sync finished, OK" for that app. A new Play never reuses an earlier session's helper.
- All six versions are wired, and x86 now serves 016. `SetCloudEnabledForApp`, `FileShare` and the UGC and Workshop
  calls are still stubs.
- Proven against real Steam before the live test: the download check only. See the live test below for a real game.
- Portal is the first test (x86, 016). Its settings file `cfg/config.cfg` goes through this API; its saves are Auto-Cloud.
- Still open: Stop does nothing during the download on the DRM route, and that route cannot turn cloud off.

## Live test 2026-12-31, Portal (400) on this Mac

- Launch: `Steam Cloud download for appId 400: finished, cloud is on`, helper `CLOUD gate=ready`.
- Read: `FileRead bytes=7449`, the size of the `cfg/config.cfg` that was in the cloud, dated January 2015.
- Write: seven `FileWrite` calls, all `result=1`, the last 8597 bytes.
- Upload: on exit Steam's `cloud_log.txt` shows `Upload OK for file cfg/config.cfg` and `Upload complete, result OK`.
  `remotecache.vdf` then reads `syncstate 1` with the sha1 of the file on disk (`eadc8de1...`).
- The mouse `sensitivity` went from 3 to 3.07 in that file.
- Steam's exit pass left all 18 Auto-Cloud files alone ("un-modified").
- Second machine: the user turned on "Reverse mouse" here (`m_pitch` 0.022 to -0.022) and saw it on in Portal there, with
  `sensitivity` 3.07 as well.
- And back: the user turned "Reverse mouse" off there. At 09:16 Portal on this Mac read the newer file (`FileRead
  bytes=8596`), showed it off, and uploaded again on exit (change number 3).

## Closed 2026-12-31, with limits

- On the way back Steam fetched the newer file itself at 09:16:02, five seconds before Play in GameLib (trigger not logged).
  GameLib's own download at 09:16:12 found nothing left to do. So the built helper has not yet been seen fetching a newer
  file on its own; spike 099 showed the same call downloading Portal's 19 files.
- Tested with a settings file only. No game has yet stored an actual save through this API.
- Not tested live: a failed download, a conflict, Offline Mode, Intel.
- Auto-Cloud games (Portal's saves among them) still do not sync through a bridge install.
- On the DRM route Stop does nothing during the download, and cloud cannot be turned off.

## Done when

A bridged game reads a save made elsewhere, writes one back, and the other machine gets it. Or, if it is not built, the game page
says that cloud saves are off.
