---
created: 2026-12-25
title: The game page says "last played in 12 hours" because Steam's LastPlayed is in the future
area: steam
severity: minor
platform: windows
ready: code
files:
  - src/frontend/screens/Game/GamePage/usePlayTime.ts
  - src/frontend/screens/Game/GamePage/playTimeSummary.ts
resolved: '2026-12-27, quick 261227-hqg: fixed and verified in code; live checks are in 2026-12-27-live-checks-of-batch-261227-hqd.md'
---

## Problem

Seen 2026-12-25 on Windows (dev build of `main`, the live check of quick 261225-wfx), after playing All Will Fall (appId 2706020) from
19:01 to 19:03 NZDT. Play time was updated, but the footer said "last played in 12 hours"; the tooltip said "Last played 26 Dec".

GameLib shows Steam's own value without change (`extra.steamLastPlayed`). Measured right after:

- Steam's `userdata/<id>/config/localconfig.vdf`: `"LastPlayed" "1798225391"`
- `steam_library.json`: `steamLastPlayed: 1798225391`
- now: `1798178955` (19:09 NZDT), so the value is 46,436 s (about 12.9 h) in the future. NZDT is UTC+13: Steam looks to have written
  local time as if it were UTC. The Windows clock and time zone were right (`date` and `date -u` agree with NZDT).

Why Steam wrote it this way (the `steam://launch/<id>/Dialog` route, this client build, or every Windows Steam) is not known.

## Solution

Do not show a last-played time in the future: treat a value past now (beyond a small skew) as "just now" in the line and today in the
tooltip, or fall back to GameLib's own end-of-session time for Steam games now that the end is seen on Windows. Test with a value 13 h
ahead. Check on Linux and macOS whether Steam writes the same skew there.
