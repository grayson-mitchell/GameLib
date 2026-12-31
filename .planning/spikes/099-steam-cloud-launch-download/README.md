---
spike: 099
idea: steam-cloud-bridged-games
name: steam-cloud-launch-download
type: standard
validates: "Given an app whose cloud files are not on this Mac, when a separate process calls IClientRemoteStorage::SynchronizeApp(app, Down), then the running Mac Steam downloads them, reports the state, and the public ISteamRemoteStorage API reads them"
verdict: VALIDATED
related: [065, 084, 094]
tags: [steam, macos, bridge, steam-cloud, remote-storage, steamclient, ipc]
---

# Spike 099: Asking Mac Steam for the launch-time cloud download

## What This Validates

**Given** Portal (400), with 19 files in Steam Cloud and none on this Mac, **when** a native process asks the running
Steam to synchronize the app downwards, **then** the files arrive and a bridged game could read them.

For todo `2026-12-30-bridged-games-have-no-steam-cloud.md`.

## Research

`cloud_log.txt` over every bridged session: Steam runs `init` when the helper registers the app and `up,AC Exit` when
it goes away. It never runs the `AC Launch,down` sync a normal launch gets. Reads would therefore see stale or missing
files, and a write could replace a cloud file the game never saw (inferred, not tried).

The public API has no download call. OpenSteamClient's dump names the internal one. Each method was resolved by its
IPC function ID high half (one matching slot each, the dumped neighbour order intact):

| Method | Slot | Use |
|---|---|---|
| `GetIClientRemoteStorage` (engine) | 24 | proven by RTTI in a forked child |
| `SynchronizeApp(u32 app, i32 type, u64 flags) -> bool` | 78 | type 1 = Down, 2 = Up; shape read from the live proxy |
| `IsAppSyncInProgress(u32)` | 79 | completion |
| `GetRemoteStorageSyncState(u32)` | 73 | 2 synchronized, 3 in progress, 4 pending in cloud, 7 conflict, 8 seen when nothing is loaded |
| `HaveLatestFilesLocally(u32)` | 74 | the gate |
| `GetConflictingFileTimestamps(u32, u32*, u32*)` | 75 | conflict |

Flags: 0 none, 2 `AutoCloud_Launch`. Only 0 was used. Flag 2 writes the launch record that lets the exit sync look for
files removed during play, so it could delete cloud files and needs its own test.

## How to Run

```bash
clang -arch arm64 -o probe probe.c
./probe scan; ./probe state 400; ./probe down 400 0
```

`read.c` reads through the pinned `libsteam_api.dylib`; `dis.c` prints a slot's offset for `otool`.

## Results

**VALIDATED** (one account, one Steam build, one app with pending files).

- `SynchronizeApp(400, Down, 0)` returned true. All 19 files were in place and the state read 2 within about 2.5 s
  (`run-400-down0.jsonl`, `steamlog-400-down0.txt`, download URLs removed).
- The public API then listed and read `cfg/config.cfg` in full, 7449 bytes (`run-400-read.txt`). A missing file reads
  as exists 0, size 0, read 0.
- The exit sync after that session changed nothing, in the cloud state or on disk (`steamlog-400-exit.txt`).
- Repeating it on a synced app, and on an app with no files: `run-edge.txt`.

**Auto-Cloud files are not visible to the API.** 18 of Portal's 19 files are Auto-Cloud, rooted at `GameInstall`. Steam
put them in its own `steamapps/common/Portal`, not in the game's bottle folder, so a bridged game does not see them.
Serving them means mapping that root to the bridge install: a separate piece of work.

**Do not delete a downloaded Auto-Cloud folder by hand.** Once a file is synced, Steam's exit sync may read its absence
as a removal. Before the download the log said it skipped the removal only because the file was still pending.

**The result comes as a callback, and only the callback is proof (added 2026-12-30, after review).** When the sync
ends, Steam posts callback `1250001` to the caller's own pipe: 12 bytes, `{u32 app, i32 EResult, u32 0}`. Read with
`Steam_BGetCallback` and `Steam_FreeLastCallback` from `steamclient.dylib`. Seen on 400 and 2371090, `EResult` 1, about
0.3 s after the call, in the same poll where `IsAppSyncInProgress` fell to 0. The state and `HaveLatestFilesLocally`
reads describe the last sync Steam knows of: on an app synced before, they read 2 and 1 even while a new sync runs, so
they cannot show that a download failed. A failed result was never seen live.

## Not tested

Offline, signed out, a real conflict, a write and its upload, flag 2, Intel Macs.
