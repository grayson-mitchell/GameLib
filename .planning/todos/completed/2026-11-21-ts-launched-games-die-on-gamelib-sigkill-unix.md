---
created: 2026-11-21
title: "A SIGKILL of GameLib leaves a bridged Steam game and its wineserver running, against 96.2 D-07"
area: process-lifetime
severity: medium
platform: macos
ready: human
resolved: 2026-12-29
resolution: "Decided: a crash leaves the bridged game open (96.2 D-07 amended), and the next GameLib start ends the Wine processes left in a per-game bottle whose game is closed (quick 261229-nlu). Not run live."
files:
  - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
  - src-tauri/crates/gamelib-proc/src/reaper.rs
  - src-tauri/crates/gamelib-proc/src/spawn.rs
---

## Problem

Phase 96.2 D-07 decided that bridged games stop with GameLib. A graceful quit does that (the
`steambridge` exit drain, completed by 96.4 gap 96.4-09-G1). A SIGKILL of GameLib (Force Quit,
`kill -9`, a crash) does not.

This todo began with games other than bridged ones dying on a SIGKILL; that half is closed, proven
live on 2026-11-29 (`88-HUMAN-UAT.md` item 3, run 88.3-22).

## What a SIGKILL leaves

96.4 live gate item 12, 2026-12-12, `kill -9` of the one `gamelib-shell` with Avernum 6 (appId 206060)
running:

- **Survived:** `Avernum 6.exe` (the game stayed open), its wineserver, the bottle's 7 Wine system
  processes (services.exe, 2 x winedevice.exe, explorer.exe, plugplay.exe, svchost.exe, rpcss.exe)
  and `gameoverlayui`. The game had lost its Steam link.
- **Gone:** the shell, the `--gamelib-reaper` child, the bridge helper and its Wine launcher.

The cause: the bridged launcher is a `Helper`-class spawn, so the reaper reclaims its process group
and nothing else. The session's wineserver and game processes are never registered with the reaper.

Checked against the code on 2026-12-24 (99-17): no later phase changed this. It has not been
re-observed live since 2026-12-12.

## Decision needed

Either make the reaper reclaim a bridged session's stamped pids and its per-game bottle's wineserver,
or amend D-07 to what the build does.
