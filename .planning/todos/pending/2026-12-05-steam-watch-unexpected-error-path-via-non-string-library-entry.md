---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch watch reaches its unexpected-error path through a library list entry that is not a string"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs (the install-folder resolve)
  - src-tauri/crates/gamelib-steamlaunch/src/procscan.rs
severity: minor
platform: any
ready: code
---

## Problem

In the TS `resolveSteamLaunchedInstallFolder`, `join(lib, 'steamapps')` sat outside the `try`, so a non-string library entry threw into the watch's unexpected-error path. The Rust replays the recorded outcome (D-18).

Source: 90.2-02 quirk 11; case `watch--posix-unexpected-error`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Skip a malformed library entry inside the folder resolve instead of ending the watch; re-record the case.
