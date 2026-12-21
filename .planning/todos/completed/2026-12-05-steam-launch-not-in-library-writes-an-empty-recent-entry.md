---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch of a title missing from the library writes an empty recent entry"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs (the recent add)
  - src-tauri/crates/gamelib-steamlaunch/src/prod.rs (Recent::add)
severity: minor
platform: any
ready: code
---

## Problem

`getGameInfo()` answered its `{}` sentinel for a title not in the library mirror, so `info_recent_add` is sent as `[{}]`. The Rust `Recent::add` takes the wire object to keep it (90.2-05, D-18).

Source: 90.2-02 quirk 1; case `launch--not-in-library-recent-add-empty`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Skip the recent add when the library has no entry, and re-record the case.

## Resolution 2026-12-21: fixed in 90.5-06

Still real at the start of the plan (`add_recent` sent `{}` for an app with no library entry). `add_recent` now returns early with no entry when the library holds none; the case `launch--not-in-library-recent-add-empty` is re-recorded without its `info_recent_add` call, with a `launch/deltas.json` entry naming the change.
