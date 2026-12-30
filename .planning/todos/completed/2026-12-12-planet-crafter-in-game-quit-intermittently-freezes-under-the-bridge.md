---
created: 2026-12-12T00:00:00.000Z
title: "Planet Crafter (1284190) in-game quit intermittently freezes the window under the bridge"
area: steam
files:
  - src-tauri/crates/gamelib-steambridge/src/helper/registry.rs
  - src-tauri/crates/gamelib-steambridge/src/session/monitor.rs
severity: medium
platform: macos
ready: live-gate
---

## Problem

Gap 96.4-08-G1 of the 96.4 live gate (2026-12-12). Quitting The Planet Crafter (1284190) from its own menu while it runs through the bridge intermittently freezes the window instead of ending the game and its helper. Truth that failed: "quitting a bridged game from its own menu ends the game and its helper".

Evidence from the gate (UAT `96.4-UAT.md`, `## Gaps` and item 3's note):

- Repro count: 1 freeze in 2 in-game quits of the session. The 17:51 quit froze; the 17:57:05 quit was clean (`Engine: 1284190 selection cleared` once, helper exited).
- At probe `quit-hang-step1` (17:52:18) `Planet Crafter.exe` (pid 96506), `UnityCrashHandler64.exe` (pid 96560), the wineserver (pid 96473) and the bridge helper were all alive at 0% CPU. The probe snapshot is in `probe.log` and `quit-hang-step1.gamelib.log` under `~/Library/Logs/GameLib/gate-96.4/`.
- The log has no quit line after the game's last Steam call at 17:49:59: `STUBCALL STEAMAPPS_INTERFACE_VERSION008.GetLaunchCommandLine`.
- Unlisted callbacks were logged just before: `CBQ unlisted iCallback=336/304/1040015` at 17:49:58.
- One Stop click at 17:54:25 ended it cleanly: `session monitor [1284190]: the game's processes are gone after 277s of play`, `stopBridgeHelper: terminating`, `Engine: 1284190 selection cleared` once, helper exited.
- Unrelated line seen during the freeze (17:51:36): `[ERROR] [Steam]: Error while reading message error=Ws(Protocol(ResetWithoutClosingHandshake))`; not triaged.

## Workaround

One Stop click on the game's tile ends the session cleanly.

## What is missing

- A repro count over more than two quits (how often it freezes, and whether it needs a long session; the freeze was at 277 s of play, the clean quits at 19 s and 27 s).
- Whether the unlisted callbacks (`iCallback` 336, 304, 1040015) or the stubbed `GetLaunchCommandLine`, the game's last Steam call, hold the quit.
- Whether the bridge helper holds the quit (the helper was alive at 0% CPU with the game), or the game under Wine does.

## Deferred by

D-964-10, the 96.4 gap pass (2026-12-12): the operator deferred this gap; it is not a blocker for the re-gate.

## Progress 2026-12-30 and 31 (not reproduced, not fixed)

- 2 more in-game quits, both clean (317 s and 405 s of play, wrapper exit code 0), so a long session alone does not trigger the freeze.
- Each completed in-game quit checked loads a second `UnityCrashHandler64.exe` just before the game goes; the frozen one never did, so it hung earlier in the shutdown.
- The missing quit line in the log is normal: the shim's `SteamAPI_Shutdown` sends nothing to the helper.
- Cause still open. A stack capture of a frozen run is needed. Notes, the watcher command and the next step: `.planning/debug/resolved/planet-crafter-quit-freeze.md`.
- 2026-12-31: 4 more in-game quits on the rebuilt shim, all clean (28 to 100 s; Steam overlay opened in 3 of them). Watched total over the two days: 6 quits, 0 freezes.

## Resolution

Closed 2026-12-31 by the operator: could not be reproduced. No fix was made and the cause was not found.

- 6 watched in-game quits over 2026-12-30 and 31, 0 freezes, against the 1 freeze recorded on 2026-12-12.
- If it comes back, open a new todo. Before clicking Stop, run the watcher from the debug notes (`.planning/debug/resolved/planet-crafter-quit-freeze.md`) so the frozen game's stacks are captured.
