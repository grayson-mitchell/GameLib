---
created: 2026-12-03T22:00:00.000Z
title: "Steam bridge relaunch after a probe, one gap left (DRM-mode gap fixed and the silent fast exit now notified, 2026-12-06): a built-in-engine (fallback) launch after the probe is unchecked"
area: steam
files:
  - src/backend/storeManagers/steam/gameLaunchOverlay.ts (prepareTcpOverlay: the `!fallbackEngine` stock stop; item 2 is the fallback branch it skips)
  - src/backend/storeManagers/steam/bottleProcessMonitor.ts (the silent 'launcher exited before any game process matched' stop, ~line 620; item 3, RESOLVED in quick 261206-cqj; listed for reference only)
  - src/backend/storeManagers/steam/gameBridgeWineLaunch.ts (item 3 fix: reportExitedBeforeStartIfDue, called from the monitor's onStopped; reference only)
  - src/backend/storeManagers/steam/bridge/drm/drmLaunchSetup.ts (item 1, FIXED in b0f4e08ee; listed for reference only)
severity: medium
platform: macos
ready: live-gate
---

## Problem

Debug session `gothic-remake-relaunch-after-qu` (fix `a947febd2`) found that on the non-DRM Steam bridge path a
relaunch after an in-game Quit failed silently until GameLib restarted. The engine pre-flight's stock
`wine --demo-status` probe boots the bottle's wineserver without the launch's sync env; a game client started with
WINEMSYNC=1 (the macOS default) that meets that server exits 1 at once. `prepareTcpOverlay` stopped that server only
when the overlay runner changed, which is true for launch 1 of a boot and false afterwards (the registry entry outlives
the game). The fix stops the stock wineserver on every CrossOver launch there.

Three related gaps were left alone on purpose. None is reproduced. Items 1 and 3 are resolved (2026-12-06); item 2
remains open.

### 1. DRM-mode relaunch: RESOLVED 2026-12-06

Debug session `steam-drm-relaunch-same-boot` (`.planning/debug/resolved/steam-drm-relaunch-same-boot.md`), fix commit
`b0f4e08ee`. The suspicion held: `drmLaunchSetup.ts` ran `endBottleSession` and `registerRunner` only inside
`if (getRunner(appId)?.runner.runnerDir !== runner.runnerDir)`, and the DRM branch of `gameBridgeLaunch.ts` runs the same
Rust `wine --demo-status` probe on every launch (`preflightCrossover`), which boots the bottle's stock wineserver
without the launch's sync env. The registry entry outlives the game, so the stop ran only on launch 1 of a boot. The fix
stops the stock wineserver on every DRM launch (new `endStockBottleSession` dep, undefined bin dir) and keeps the
previous-runner stop conditional, as in `a947febd2`.

Live-confirmed 2026-12-06 on Grim Dawn (219990): the same-boot relaunch logged the stop line before `drm setup ready`,
matched `grim dawn.exe`, and never logged `launcher exited before any game process matched`. Caveat: there was no
pre-fix live repro, so that the relaunch failed before the fix rests on the code reading plus the Gothic Remake twin.

### 2. Built-in-engine (fallback) launches after a probe

The fix skips the stop when the selection is a fallback (Wine-Staging) engine, and a unit test pins that no CrossOver
session end happens there. The probe still runs first, so its CrossOver wineserver lingers about 3 s while a Staging
client starts. Not checked whether a Staging client is hurt by that (a different wine build normally refuses a foreign
wineserver rather than joining it). Needs one live relaunch on a Staging-engine title.

### 3. The failure is silent to the user: RESOLVED 2026-12-06

Quick `261206-cqj` (commits `ace985bfd` and `75819723a`). A bridge launch whose wine process exits on its own before the
process monitor ever matched a game process now shows `Game didn't start` / "<title> exited before it started. Check the
launch log (Settings > Logs).", through the launch deadline's `showEngineDialog` surface (OS notification plus an in-app
MESSAGE dialog, tag `exited-before-start`). The gate, `reportExitedBeforeStartIfDue` in `gameBridgeWineLaunch.ts`: the
monitor's stop reason is `launcher-exited-before-match`, the exit is the launch's own (its launch record was still
current), the launch deadline did not fire, the direct-launch needs-Steam notice was not pushed, and the wrapper's exit
code is not 0 (an undefined code, from a signal, counts as abnormal). It stays silent, each pinned by a test in
`bridgeExitedBeforeStart.test.ts` and `bottleProcessMonitor.test.ts`, on: the game ran and quit (`game-gone`), the monitor
giving up on ps (`ps-unavailable`), user Stop, a superseding launch, a wine spawn rejection, the launch deadline, a
launcher that exited 0, a launcher that handed off to a process inside the install root (recorded as a match), and a
launch without Steam that already has its own notice. Caveat: not live-checked. The Gothic and Grim Dawn causes are
fixed, so no current fast-exit repro exists and the evidence is unit and source level only. A launcher that hands off
outside the install root and exits non-zero would still show the notice.

Original report, kept for history:

When the game's client exits before any process matches, `bottleProcessMonitor` logs one info line, sends the terminal
`done`, and the Play button flips Launching -> Play with no message. The operator had no way to tell this from "nothing
happened" and found the cause only from the logs. A notification such as "<game> exited before it started; see the
log" would have made this a one-minute report. Before adding it, check which legitimate paths also take this branch
(a launcher that hands off and exits) so it does not fire on a healthy launch. Code-ready on its own, any platform.
