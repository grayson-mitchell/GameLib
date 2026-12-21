---
status: diagnosed
trigger: "Phase 90.5 UAT gap G-90.5-1: WazHack (264160) installed through GameLib's own install, Launch without Steam on. Launch from GameLib: game starts and keeps running, Steam opens an install-location window at the same time; after quitting, no early-exit offer-play dialog. Related: Stellaris (281990) launched without Steam got no claim dialog."
created: 2026-12-21T14:35:00+13:00
updated: 2026-12-21T14:50:00+13:00
goal: find_root_cause_only
---

## Current Focus

hypothesis: CONFIRMED (three separate causes, see Resolution.root_cause)
test: n/a (diagnosis complete)
expecting: n/a
next_action: hand back to the caller (plan-phase --gaps) with root cause, artifacts, missing

## Symptoms

expected: With Launch without Steam on, WazHack starts without Steam; quitting it inside 15 s shows the offer-play dialog at the 10 s grace; Play with Steam turns the setting off and starts the game through Steam.
actual: GameLib-installed WazHack launched and kept running; a Steam install-location window opened at the same time; user quit "after a few seconds"; no offer-play dialog appeared.
errors: none (Steam console_log: `LaunchApp failed with AppError_18` for steam://run/264160)
reproduction: Install a Steam game through GameLib's own install while Mac Steam is running; turn on Launch without Steam for a game whose binary ships/links libsteam_api and calls SteamAPI_RestartAppIfNecessary; Play.
started: first live run of 90.5 UAT item 1 (2026-12-21)

## Eliminated

- hypothesis: GameLib itself opens steam://install or steam://run on the direct-launch path
  evidence: launch_mac_native_without_steam / launch_without_steam (direct.rs) make no opener call; gamelib.log has no openExternal/steam:// line between 14:15:32 and 14:15:52; the only Steam-side URL is `steam://open/steam://run/264160` at 14:15:37 (5 s after the spawn) with no `ExecCommandLine` line (GameLib/`open` launches log one, as on 2026-12-07 21:23:16).
  timestamp: 2026-12-21T14:40:00+13:00
- hypothesis: user theory "no ACF, so Steam sees nothing"
  evidence: appmanifest_264160.acf exists (StateFlags 4, buildid 9044149, written 14:15:08 by the depot install) in the default library. The real gap is that the RUNNING Steam never read it (see Evidence).
  timestamp: 2026-12-21T14:40:00+13:00
- hypothesis: Steam's install window counted as a claim/successor and suppressed the offer
  evidence: gamelib.log shows `following ... (late look)` then `no successor at the confirm scan`; no claim/other-successor line; the follow was never armed with hooks because the exit was not early.
  timestamp: 2026-12-21T14:42:00+13:00
- hypothesis: Stellaris no-dialog is the same cause as WazHack (GameLib-installed, unadopted)
  evidence: Stellaris 281990 is listed in Steam's libraryfolders.vdf (library "1") so Steam knows it; its run in gamelib.log is a Paradox Launcher hand-off, not a Steam relaunch.
  timestamp: 2026-12-21T14:44:00+13:00

## Evidence

- timestamp: 2026-12-21T14:36:00+13:00
  checked: ~/Library/Logs/GameLib/gamelib.log lines 225-250
  found: 14:15:08 install finished, `recorded pending Steam adoption for 264160 (Steam pid 66411)`. 14:15:32 `launching appId 264160 without Steam (per-game setting)`, `carries warning steam-api`, started kind mac-native. 14:15:52 `the launch process exited 19959 ms after start (on its own)` then `following ... (late look)` and `follow ended: no successor at the confirm scan`.
  implication: the leader lived 19.96 s, over DIRECT_LAUNCH_EARLY_EXIT_MS (15 000), so `early=false` -> FollowKind::Late with no offer hooks. The user's "a few seconds" was ~20 s; the Steam window appeared at +5 s.
- timestamp: 2026-12-21T14:37:00+13:00
  checked: ~/Library/Application Support/Steam/logs/console_log.txt (14:15) and gameprocess_log.txt
  found: 14:15:37 `ExecuteSteamURL: steam://open/steam://run/264160` / `steam://run/264160`, `LaunchApp changed task to UpdatingAppTicket`, `LaunchApp failed with AppError_18`, `Failed`. 14:15:39 `Game process added: AppID 264160 "" ProcID 72743` (game attached via its Steam API; no path). 14:15:54 removed. content_log.txt has NO 264160 entry on 2026-12-21 (no install state registered). On 2026-12-07 (app adopted by Steam) the same URL at 21:23:33 went `RunningInstallScript ... Completed` with no failure.
  implication: the URL came from the game process (5 s after launch), and the live Steam had no installed state for 264160, so LaunchApp failed and Steam showed its install-location window.
- timestamp: 2026-12-21T14:38:00+13:00
  checked: Steam libraryfolders.vdf (mtime 14:08, before the install) and store_cache/steam_pending_adoption.json
  found: library "0" apps list lacks 264160. Pending-adoption record for 264160 (recordedAt 14:15:08, steamPid 66411) still present; `pgrep -x steam_osx` = 66411, i.e. the same Steam process, never restarted, never adopted.
  implication: GameLib's native install writes the ACF but a running Steam only adopts it after a Steam restart (the pending-adoption flow). That adoption was still pending when the game ran.
- timestamp: 2026-12-21T14:39:00+13:00
  checked: WazHack.app/Contents/Resources/Data/Managed/Game-Plugins.dll and Facepunch.Steamworks.Posix.dll strings; PlugIns/libsteam_api.bundle
  found: Game-Plugins.dll references SteamClient + RestartAppIfNecessary; Facepunch wrapper exports SteamAPI_RestartAppIfNecessary; libsteam_api.bundle is shipped (the cause of `warning steam-api`).
  implication: the game itself asks Steam to run app 264160 when it was not started by Steam. It does not quit afterwards (it kept running; same as 2026-12-07).
- timestamp: 2026-12-21T14:41:00+13:00
  checked: play.rs run_dispatch/without_steam (L482-523) vs adoption_gate caller (play.rs L595, in the normal Steam route only)
  found: with the setting on, `without_steam` calls direct::launch_without_steam and never reaches `adoption::play_gate`. The gate (restart Steam when an adoption is pending) runs only for the normal Steam launch.
  implication: an unadopted GameLib install launched without Steam skips the one check that would have made Steam adopt it first.
- timestamp: 2026-12-21T14:46:00+13:00
  checked: gamelib.log lines 304-325 (Stellaris) and the poller code
  found: Stellaris leader exited 370 ms after start; follow saw the Paradox Launcher take over (`another process took the launch over; nothing was offered`); 14:26:14 game pids under the folder, no claim line. `gamelib-steampoll/src/running.rs` RunningPoll::for_platform: the Darwin probe is registry.vdf only (comment: scan would also report games launched without Steam); Steam's registry.vdf on this Mac is 615 bytes with no RunningAppID. watch.rs `poller_reports()` reads that poller's `last_known`.
  implication: on macOS the follow's `claim` is always false, so `on_claim` (offer to turn the setting off) can never fire there; a real Steam relaunch looks like `on_other_successor` (retract only). Separate from the WazHack gap and a reason the Stellaris claim cannot be produced even if Steam did take over.

## Resolution

root_cause: |
  Three causes (AND-gate fires for the install dialog):
  (A) Steam install dialog. The game binary (WazHack, Facepunch Steamworks, ships libsteam_api; GameLib logs `warning steam-api`) calls SteamAPI_RestartAppIfNecessary, which opens steam://run/264160 about 5 s after launch. The running Steam has not adopted GameLib's native install (ACF is on disk, but Steam never re-read it: pending-adoption record from 14:15:08 against the same Steam pid 66411, app absent from libraryfolders.vdf, no content_log entry), so LaunchApp fails (AppError_18) and Steam shows its install-location window. GameLib code does not open it. The code gap is that the launch-without-Steam branch (play.rs run_dispatch -> without_steam -> direct::launch_without_steam) skips adoption::play_gate, the only place a pending adoption is resolved (Steam restart) before a launch.
  (B) No offer-play dialog. Not a bug: the launch process exited 19 959 ms after start, past DIRECT_LAUNCH_EARLY_EXIT_MS (15 000), so direct.rs classed it a late exit (FollowKind::Late, no hooks, `no successor at the confirm scan`). The user's quit took ~20 s, not "a few seconds" (the Steam window appeared at +5 s, game tracked by Steam +7 s, quit at +20 s).
  (C) Latent, separate (Stellaris, test 2): on macOS the follow's Steam-claim signal is always false (the periodic RunningAppID poller reads registry.vdf only, and Mac Steam writes no RunningAppID), so `on_claim` / direct-launch-exit-offer-setting-off cannot fire on macOS; a real Steam relaunch is reported as an ordinary successor (retract only). Stellaris itself was a Paradox Launcher hand-off with Steam not involved, so it was not claimed regardless.
fix: ""
verification: ""
files_changed: []
