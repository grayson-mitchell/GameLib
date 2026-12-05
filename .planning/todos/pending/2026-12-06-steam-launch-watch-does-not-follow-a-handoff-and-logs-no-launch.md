---
created: 2026-12-05T19:20:00.000Z
title: "Steam launch watch loses a game that hands off to another process, so Play never shows playing and Stop is unreachable"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/watch.rs
  - src-tauri/crates/gamelib-steamlaunch/src/stop.rs
severity: medium
platform: macos
ready: live-gate
---

## Problem

Found by the 90.2-29 live gate on the signed v0.15.0 (item 4 of `90.2-HUMAN-UAT.md`, gap G-90.2-4-WATCH).

With "Launch without Steam" on and Steam quit:

- WazHack (264160) uses the Steam API, so it relaunched through Steam. GameLib's toast explained that correctly, but the
  Play button never changed to playing although WazHack was running.
- Stellaris (281990) launched without Steam (the core claim holds), then handed off to the Paradox Launcher, a separate
  app. The Play button never changed to playing, so Stop could not be reached.

`gamelib.log` has no launch or watch lines at all for these plays (only the setting toggle and the achievement cache),
so there is nothing to diagnose from. With Steam open, a normal Play of WazHack did show playing, and Stop closed it.

## Fix

1. Log the launch and the watch's decisions (started, which pid or claim it follows, why it ended) for every launch
   route, names and counts only.
2. Make the watch follow a hand-off: a Steam-API game relaunched by Steam (its RunningAppID claim or the folder pid
   scan) and a launcher hand-off (pids running from the install folder, or a known launcher mapping), so playing and
   Stop work for both. Re-run item 4's launch-without-Steam step on a signed build.
