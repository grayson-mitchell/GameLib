---
created: 2026-12-05T12:00:00.000Z
title: "Steam Play gate probes the Steam pid even when the adoption reading already decides"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (play_gate)
severity: minor
platform: any
ready: code
---

## Problem

The `pgrep` spawn is in every gated Play, and a malformed reading is treated like a rejected one. The Rust keeps both (D-18).

Source: 90.2-04 quirk 10; case `adoption--play-read-fails-steam-rewrote-acf-clears`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Probe only when the reading leaves the decision open, and tell a malformed reading apart in the log; re-record the case.


## Resolution 2026-12-08

Fixed in 90.4-01. `play_gate` now calls `read_adoption` first and probes the Steam pid (and reads the ACF) only when the reading is `None`; `decide_play_adoption` reads the pid only without a reading, so no decision changes. `read_adoption` now logs a warn (`adoption reading for <appId> did not parse (steampoll_adoption_read); treating it as unreadable`) for a reply that does not parse, telling it apart from a rejection. The eight Play cases that have a reading each lost their first spawn, the gate's probe: `adoption--play-linux-restart-launched`, `-play-reading-adopted-clears-and-proceeds`, `-play-reading-steam-not-running-clears`, `-play-restart-launched`, `-play-restart-refused-game-running`, `-play-restart-refused-quit-timeout`, `-play-restart-refused-wrap-owed-verdict-rejects` and `-play-signed-out-opens-steam` (the restart cases keep their later quit-wait probes). The `-play-read-fails-*` cases are unchanged. Delta lines are in `golden/adoption/deltas.json`.
