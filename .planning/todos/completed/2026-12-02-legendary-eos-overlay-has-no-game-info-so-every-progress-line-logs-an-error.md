---
created: 2026-12-02T06:10:00.000Z
title: "Each EOS overlay install progress line logs `Requested game 98bc... was not found in library` and `Could not get game info`, then `Progress for : ...` with an empty title"
area: legendary
files:
  - src/backend/storeManagers/legendary/games.ts (onInstallOrUpdateOutput, getGameInfo)
  - src-tauri/crates/gamelib-legendary/src/progress_sink.rs
  - src-tauri/crates/gamelib-legendary/src/game/mod.rs (game_view)
  - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/eos/eos--install--macos-fresh.json
severity: minor
platform: any
ready: code
status: "RESOLVED 2026-12-09 by 91.1-22: the progress sink titles the EOS overlay's progress lines `EOS Overlay` (`EOS_OVERLAY_TITLE`) and makes no library lookup for its app name, so an overlay install logs no `Requested game ... was not found in library` warning and no `Could not get game info` error, and its info lines read `Progress for EOS Overlay: ...`. The four install cases that send progress replay under the named delta `eos-overlay-progress-has-a-fixed-title` in golden/eos/deltas.json."
resolves_phase: "91.1"
---

## Problem

Recorded by the 91-10 eos golden (D-20 candidate 4), copied by 91-17 (D-15). The overlay is not a library title, so the progress sink's title lookup (`game_view`) finds no entry: for every progress update it writes a warning and an error under the `Legendary` prefix before the `Progress for : <percent>...` info line, whose title is empty. A full overlay install writes two false alarms per update into `gamelib.log`.

## Solution

Not part of the port. Give the overlay's progress a fixed title (`EOS Overlay`) and skip the library lookup for its app name, in the progress sink. The `-y` install's log lines in every `golden/eos` install case change with it.
