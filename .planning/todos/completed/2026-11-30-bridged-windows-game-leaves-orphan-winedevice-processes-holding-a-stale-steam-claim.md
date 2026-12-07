---
created: 2026-11-30T06:00:00.000Z
title: "A bridged Windows game leaves orphaned winedevice.exe processes that Mac Steam tracks as the game, holding a stale playing claim that makes another device's launch disconnect the Mac"
area: steam-bridge
severity: medium
platform: macos
ready: live-gate
files:
  - src/backend/storeManagers/steam/gameBridgeLaunch.ts
  - src/backend/enginewine/bottles.ts
found_by: 'debug session play-here-other-device (2026-11-30): a PC launch prompt named a game nobody was playing, then disconnected the idle Mac session.'
---

## Problem

After a bridged Windows game (Gothic 1 Remake, AppID 1297900, bottle `GameLibSteamBridge-1297900`) is played on the Mac, Wine
device processes from its bottle can outlive the game. Mac Steam registered them as tracked processes of the game, so
Steam's running list never emptied, the Mac session kept a "playing Gothic 1 Remake" claim with the CM, and the Mac
re-announced it at every logon. The Mac looked idle to the operator for days.

Effects observed on 2026-11-30:

- A launch on the PC (same account) showed Steam's prompt "you are logged in on another computer already playing gothic 1
  remake. Launching X here will disconnect the other session from steam", although nothing was playing on the Mac. Confirming
  it logged the whole Mac session off (`RecvMsgClientLoggedOff('Logged In Elsewhere')`, no auto-reconnect).
- The Mac's own sign-in while the PC played logged the PC session off.
- An unguarded `BKickOtherPlayingSession` from the Mac helper logged the Mac itself off (the Mac was the claim holder).
- The same stale claim may explain some of the "Logged In Elsewhere" drops in
  `.planning/debug/resolved/bridged-launch-kicks-other-session.md` (unverified).

## Evidence (Mac, 2026-11-30)

- Mac `gameprocess_log.txt`: `AppID 1297900 adding PID 93824` at 2026-11-28 16:09:44, `adding PID 93841` at 16:09:45 and
  `adding PID 99968` at 16:35:44. PIDs 93841 and 99968 were `C:\windows\system32\winedevice.exe`, parent launchd (PID 1),
  started 2026-11-28 16:09:45 and 16:35:43, still alive on 2026-11-30 at 18:42 with about 32 CPU-minutes each.
- Later runs added more PIDs for the same AppID (2026-11-29 13:19, 20:23, 21:51-21:52: 4790, 4795, 5079, 5080) that were never
  reported as exited either.
- When Mac Steam quit at 18:41:28 its tracker closed out the game (`Game 1297900 going away; no longer tracking PID 93841` and
  `PID 99968`). The new logon at 18:41:37 had no `SSGL: logged on while running` line, which is present at every earlier logon
  that carried a non-empty running list (first seen 2026-11-03).
- No bottled Windows Steam, wineserver, helper or game process was running; only the two orphans.
- The orphans ignored SIGTERM; SIGKILL removed them (the orchestrator killed PIDs 93841 and 99968 on 2026-11-30).
- `localconfig.vdf` `LastPlayed` for 1297900 was stamped 2026-11-30 18:10:50, the second the Mac was disconnected.

## Solution

Not yet diagnosed. Leads, unverified:

- Find why `winedevice.exe` is not terminated when the bridged game and its bottle session end (bottle teardown, wineserver
  shutdown, `wineboot -k`), and make the bridged-launch teardown terminate the bottle's remaining processes (SIGKILL if
  SIGTERM is ignored), bounded, through `gamelib-proc` on the Rust side per the spawn rules.
- Consider a bridged-game exit check that notices Mac Steam still tracking a game whose process tree is gone or reduced to
  Wine device processes, and says so, because the account then looks like it is playing.
- Live gate: play a bridged Windows game to exit, then confirm no `winedevice.exe` survives, `gameprocess_log` shows
  `Remove <appid> from running list`, and `--steam-playing-session` from the PC side shows no phantom game.

## Notes

- GameLib's own log of the Nov 28-29 Gothic runs is gone: `gamelib.log` and `gamelib.log.old` only cover the current dev
  session (from 17:53 on 2026-11-30), and `~/Library/Logs/GameLib/games/` has no 1297900 entry. The launch route flags and
  the way the last run ended cannot be recovered. Bridge launch and exit should be logged somewhere that survives a dev restart.
- Why Gothic's processes were registered under the game even though they are bottle infrastructure was not established.
