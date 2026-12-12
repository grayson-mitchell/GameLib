---
created: 2026-11-21
title: "A SIGKILL of GameLib leaves a bridged (Steam) game running, against D-07 (bridge arm; non-bridge arm resolved in 88.3-22)"
area: process-lifetime
severity: medium
platform: any
ready: blocked
files:
  - src/backend/process/runner.ts
  - src-tauri/crates/gamelib-proc/src/spawn.rs
---

## Problem

Phase 83 plan 83-08 registers the sidecar's process group with the SIGKILL reaper (D-10, D-11). On macOS and Linux a
SIGKILL of GameLib (Force Quit, `kill -9`, a crash) now makes the reaper kill that whole group, and the group holds every
game the TS runner launched, because the TS runner spawns games as plain children of the sidecar.

Before Phase 83 those games survived a SIGKILL by accident: the sidecar was killed, its children were reparented to
init and kept running. That was the behaviour of an orphaned tree, not a designed guarantee. After this plan a player who
Force Quits GameLib mid-game loses the game process.

## What did not change

- A graceful quit and Windows already killed these games (the sidecar group SIGTERM on unix, the kill-on-close Job on
  Windows), so no platform lost a guarantee it had on purpose.
- `steam://rungameid/...` launches are Steam's processes, not the sidecar's, and survive.
- Rust-spawned `SpawnClass::Game` trees (own session via `setsid`, never registered with the reaper) survive.

## Fix

Move games out of the sidecar's group so the reaper never sees them: the TS launch path (Phase 88, the launch port) and
the bridge slices (Phases 95-97) spawn games through `gamelib_proc::spawn::spawn_game` (`SpawnClass::Game`). Until then
this is the accepted D-15 interim. Blocked on those phases; recheck when Phase 88 lands.

Recorded in `83-HUMAN-UAT.md` ("Known behaviour change (D-15)") and in the 83-08 SUMMARY.

## 88.3-22 update, 2026-11-29: resolved for non-bridge launches, proven live

Phase 88 (D-05) moved non-bridge game launches into Rust: the game is spawned as `SpawnClass::Game`, in its own session,
never registered with the reaper, so a GameLib SIGKILL no longer takes it down. The live gate (`88-HUMAN-UAT.md` item 3,
run 88.3-22 on the signed v0.14.0 build, CDHash `8687e3e1...`) proves it on a CrossOver title: `kill -9` of the app pid
only, then the reaper and sidecar were gone within 2 s while the game's processes (a wineserver, `nile`, the Wine
wrapper and two game executables) kept their pids, process groups and start times. The reopen printed
`launch re-adoption: 1 adopted, 0 removed, 0 owed scripts, 0 skipped`, the card and the page showed Playing, and at the
game's exit playtime was recorded and the after-launch script ran. The native macOS half was proven live on the
dev build only (item 3 of the earlier session), not on the signed one.

Still open, so the file stays in `pending/` with its triage keys unchanged: **bridge (Steam) launches** keep the D-15
interim until Phases 95 to 97, and no bridge title was used in the gate (a Steam bridge title is excluded by design).

## 96.2-13 update, 2026-12-11: D-07 folds the bridge arm as a disposition

Phase 96.2 (D-07) decided that **bridged games stop with GameLib**: a graceful quit now ends every running bridged game, its
launcher and its wineserver through the `steambridge` exit drain (`session::stop::exit_stop`, 96.2-13), which signals only
the stamped pids the session recorded, in one pass inside the 5 s exit budget, and spawns nothing. So the bridge arm of this
todo is no longer "the game should outlive GameLib" but "the game ends with GameLib", and the Rust bridge launcher is a
`SpawnClass::Helper` child (the reaper's), not a `Game` one.

What a quit does not cover, and why the arm is not closed yet: a **SIGKILL** of GameLib (Force Quit, `kill -9`, a crash)
skips every exit path, and the reaper reclaims helpers only, so the bridged launcher goes with the reaper but the
wineserver and the game processes it left behind stay running. The bridge arm closes when 96.4's live gate observes a
quit during a run (96.2-23, Q8) and records what a SIGKILL leaves.

## 96.4 disposition (bridge arm)

2026-12-12, from 96.4 live gate item 12 (recorded, not judged there). After `kill -9` of the one `gamelib-shell` with Avernum 6
running (bridged, appId 206060), the **survivors** were the game `Avernum 6.exe`, its wineserver, the bottle's 7 Wine system
processes (services.exe, 2 x winedevice.exe, explorer.exe, plugplay.exe, svchost.exe, rpcss.exe) and `gameoverlayui`; the game
stayed open. The **gone** set was the shell, the `--gamelib-reaper` child (not observed at exactly +15 s), the bridge helper and
its wine launcher. So the surviving game lost its Steam link.

D-07 (96.2) is the intended behaviour: **bridged games stop with GameLib by design** (a SIGKILL is reaped for `Helper`-class
children). Item 12 contradicts it plainly: a SIGKILL does **not** stop a bridged game today. The same live gate found the
graceful quit also leaves the bottle's Wine system processes behind (gap 96.4-09-G1, items 8 and 9), so the exit-side reaping
of a bridged session is incomplete on both paths: the drain signals only the stamped pids, and the reaper only reclaims the
helper's group, never the wineserver or game.

Not closed: the bridge arm is unresolved, so the file stays in `pending/` (title narrowed to the bridge arm; triage keys
unchanged). The fix belongs to gap planning (`/gsd-plan-phase 96.4 --gaps`) together with 96.4-09-G1: either make the reaper
reclaim the bridged session's stamped pids, or amend D-07 to what the build does. That is a decision for the operator.
