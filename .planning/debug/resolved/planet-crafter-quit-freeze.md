---
status: closed-not-reproduced
trigger: "Planet Crafter (1284190) in-game quit intermittently freezes the window under the bridge"
created: 2026-12-30
updated: 2026-12-31
---

## Current Focus

hypothesis: (open) a thread is blocked during Unity shutdown; candidates are the shim (SteamAPI_Shutdown on g_bridge_lock, or the gl_cb_unregister in-flight spin) or the engine/graphics teardown, unrelated to the bridge
test: capture native stacks of the game and helper while it is frozen (automatic watcher), with a baseline of a healthy run
expecting: a blocked frame inside steam_api64.dll puts it on the shim; none there puts it on Unity, D3DMetal or the overlay
next_action: wait for a natural recurrence (not reproduced in 6 watched quits, 2026-12-30 and 31). When it freezes, do not click Stop first: start `~/Library/Logs/GameLib/planet-quit-freeze/watch.sh 'Planet Crafter\.exe *$' ~/Library/Logs/GameLib/planet-quit-freeze` (it captures an idle game about 20 s after it starts), then Stop, then compare the HANG capture with the baselines

## Symptoms

- expected: quitting from the game's own menu ends the game and its helper
- actual: intermittently the window freezes, game and helper alive at 0% CPU; one Stop click recovers
- errors: none in the GameLib log
- timeline: seen 2026-12-12 17:51 (96.4 gate); never explained
- reproduction: live only, 1 freeze recorded
- source todo: `.planning/todos/completed/2026-12-12-planet-crafter-in-game-quit-intermittently-freezes-under-the-bridge.md`

## Eliminated

## Evidence

- timestamp: 2026-12-30
  checked: saved gate-96.4 and gate-97.3 logs, overlay wine traces of 2026-12-22 to 2026-12-29
  found: each in-game quit confirmed in the logs loads a second UnityCrashHandler64.exe 1 to 2 s before the game goes (17:57:03, 22:26:20, 22:54:10). The frozen run never did. The late handler also shows in other Unity titles' traces (1621690, 1782460, 593280).
  implication: the late handler looks like part of a completed quit, not a sign of the freeze; the freeze is before that point
- timestamp: 2026-12-30
  checked: shim SteamAPI_Shutdown, gl_cb_unregister, gl_cr_unregister; helper serving loop
  found: Shutdown sends nothing to the helper, so an absent quit line in the log is normal. It waits without limit on g_bridge_lock; the unregister loops wait without limit while another thread is inside the same callback's Run.
  implication: two possible unbounded waits in the shim, neither shown to be hit
- timestamp: 2026-12-30
  checked: operator live runs with the watcher on (`~/Library/Logs/GameLib/planet-quit-freeze/`)
  found: 2 in-game quits, 2 clean, after 317 s and 405 s. Healthy baselines captured for both; no freeze captured.
  implication: a session longer than the frozen one's 277 s is not enough to trigger it
- timestamp: 2026-12-31
  checked: 4 more operator in-game quits with the watcher on, on the rebuilt shim (`steam_api64.dll` 775168 bytes, was 748544)
  found: 4 clean (48, 28, 100 and 99 s of play), wrapper exit code 0 and the late crash handler each time. The Steam overlay was opened in 3 of the 4.
  implication: overlay use before the quit is not enough to trigger it; still no stack from a frozen run, so no hypothesis is confirmed or eliminated

## Resolution

root_cause: not found. Closed 2026-12-31 by the operator as not reproducible (6 watched quits, 0 freezes).
fix: none
verification: none; the two unbounded waits noted in the shim were never shown to be hit
files_changed: []
