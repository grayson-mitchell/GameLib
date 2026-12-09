---
status: diagnosed
trigger: "adoption-record-cleared-on-steam-quit: with a pending Mac Steam adoption record and Steam quit, Restart Steam now should still be offered; instead quitting Steam makes the record clear itself (UAT 90.4 test 2, G-90.4-2)"
created: 2026-12-09T19:25:00+13:00
updated: 2026-12-09T19:40:00+13:00
goal: find_root_cause_only
---

## Current Focus

hypothesis: CONFIRMED. The macOS pid rule in the adoption watch reads "recorded Steam pid not in the live pid list" as adoption evidence, and a quit Steam (live list = []) satisfies it, because the only thing that can refute it (the helper's install state) cannot answer for a stopped Steam. Not a real Steam adoption.
test: n/a (diagnosis complete)
expecting: n/a
next_action: return ROOT CAUSE FOUND to the caller; the fix needs a user decision on the model (see Resolution.fix_direction)

reasoning_checkpoint: not applicable (find_root_cause_only; no fix applied)

## Symptoms

expected: Pending adoption record survives a normal Steam quit (Steam menu > Quit), so the stopped-Steam branch of Restart Steam now (`start_steam_for_pending_record`, src-tauri/crates/gamelib-steamlaunch/src/adoption.rs ~L1350, called from `run_restart_now` ~L1493) can run.
actual: User: "when you quit steam shortly after the restart steam button is replaced by a 'open steam' button. that open steam button then disappears after 1-2 secs! (not sure why the second button appears, that seems superfluous."
errors: gamelib.log 2026-12-09: 19:22:17 recorded pending Steam adoption for 395420 (Steam pid 46954); 19:22:41 [ERROR] [Steam] Error while reading message error=Ws(Protocol(ResetWithoutClosingHandshake)) (Steam quitting); 19:22:42 [Steam] pending adoption for 395420 cleared: adopted-by-watch; 19:22:42 steamAdoptionState appId=395420 adopted. Same pattern for 245410 (19:18:27 recorded, 19:19:22 adopted-by-watch).
reproduction: UAT test 2. macOS, steamExperimentalInstallApp=false, Steam running+signed in; install a Steam game via GameLib (native depot install); quit Steam.
started: Discovered during UAT 2026-12-09. Phase 90.4 plan 02 added the stopped-Steam restart path; only scripted goldens covered it.

## Eliminated

- hypothesis: Steam really adopted the install at shutdown (it rewrote appmanifest_395420.acf on exit)
  evidence: ACF mtime was 19:22:17, the same second GameLib wrote it at install end, and stayed so through Steam's LogOff (19:22:35) and Shutdown (19:22:38); content is GameLib-authored (no LauncherPath/TargetBuildID/StagingSize/LastPlayed keys, which Steam-authored ACFs in the same folder carry). Steam is not running afterwards (no steam_osx process).
  timestamp: 2026-12-09T19:30

- hypothesis: the content_log "Loaded N apps from install folder" rescan evidence fired
  evidence: Steam's content_log.txt last write is 19:20:23 (Steam startup, "Loaded 27 apps"), which is before the watch began at 19:22:17; no line appears after it. The watch's cursor only counts lines after registration.
  timestamp: 2026-12-09T19:31

- hypothesis: the helper (GetAppInstallState bit 4) fired
  evidence: during LogOff/shutdown the helper answers signed-out (state None) or steam-not-running; the state with bit 4 cannot be read from a Steam that has logged off. Steam never loaded the app (see first entry).
  timestamp: 2026-12-09T19:32

- hypothesis: a boot/Play/uninstall path cleared the record rather than the watch
  evidence: the log cause word is adopted-by-watch (ClearCause::AdoptedByWatch, only call site `on_adoption_state` when the poll emitted adopted=true), and both clears land exactly on the watch's 5 s tick grid (record 19:22:17 -> ticks :22 :27 :32 :37 :42; record 19:18:27 -> ... 19:19:22 is tick 11) 4 s after Steam's own Shutdown line (19:19:18 and 19:22:38 in bootstrap_log.txt).
  timestamp: 2026-12-09T19:33

## Evidence

- timestamp: 2026-12-09T19:26
  checked: src-tauri/crates/gamelib-steampoll/src/adoption.rs `evaluate` (L541-552) and `steam_process::list_steam_client_pids`
  found: after the ACF, log and helper-bit-4 checks, macOS runs `if args.steam_pid > 0 { if let Some(live) = pids { let refuted = cache.helper_state.is_some(); if !live.contains(&args.steam_pid) && !refuted { adopted=true; evidence="pid" } } }`. `pgrep -x steam_osx` exit 1 maps to `Some(vec![])` (a definite empty list), so a quit Steam satisfies `!live.contains(pid)`; the helper answers SteamNotRunning, so `helper_state` is None and nothing refutes it.
  implication: a stopped Steam reads adopted=true with evidence "pid" on the first tick after the process exits, on macOS only (Windows/Linux return before this block).

- timestamp: 2026-12-09T19:27
  checked: src-tauri/crates/gamelib-steampoll/tests/adoption.rs
  found: `on_macos_a_recorded_pid_that_is_no_longer_live_reads_adopted` pins both "Steam restarted (different pid)" and "Steam is not running at all (pgrep exit 1)" as adopted/pid. The Linux and Windows twins (`on_linux_a_stopped_steam_with_a_recorded_pid_is_never_adopted`, `on_windows_a_stopped_steam_with_a_recorded_pid_is_never_adopted`) pin the opposite. 81-05-SUMMARY: "never reads a Steam pid change or a stopped Steam as adoption off macOS".
  implication: the macOS behaviour is intentional Phase 81 design, not an accident of the code.

- timestamp: 2026-12-09T19:28
  checked: 81-RESEARCH.md L246 and adoption.rs `adoption_tail` doc / `decide_play_adoption`
  found: Phase 81 model: "else Steam not running -> no record (next Steam start adopts)". `adoption_tail` writes a record only when Steam runs (`let Some(pid) = pid`) and drops a stale one otherwise; `decide_play_adoption` returns ClearAndLaunch when `reading.steam_running == Some(false)` on every platform.
  implication: on macOS a stopped Steam + pending record is, by design, a state that never persists: not written at install end, cleared by Play, cleared by the watch.

- timestamp: 2026-12-09T19:29
  checked: 90.4-02-PLAN.md and the completed todo 2026-12-05-steam-restart-now-with-record-fires-exit-at-a-stopped-steam
  found: the stopped-Steam branch came from reading the TS-port golden `adoption--restart-steam-not-running-with-record` (a scripted case, "Source: 90.2-04 quirk 1"), not from an observed live state. 90.4-02 assumed a record outlives a stopped Steam.
  implication: Phase 81's model (stopped Steam => record dropped) and Phase 90.4-02's premise (stopped Steam => record persists, Restart Steam now starts it) contradict each other on macOS.

- timestamp: 2026-12-09T19:30
  checked: real files (read-only). ~/Library/Application Support/Steam/steamapps/appmanifest_395420.acf (before the user uninstalled the game at ~19:27); Steam logs
  found: ACF mtime 19:22:17, StateFlags 4, buildid 939098, no Steam-authored keys. bootstrap_log.txt: Startup 19:04:14 / Shutdown 19:19:18; Startup 19:20:20 / Shutdown 19:22:38. connection_log.txt: LogOff() 19:22:35, Logged Off 19:22:36, "Log session ended" 19:22:38. content_log.txt last line 19:20:23. 245410's ACF is gone (force-uninstalled 19:18:38, bridge-installed). steam_pending_adoption.json is empty. No steam_osx process.
  implication: Steam never adopted either install; the clears are the pid rule. The evidence kind "pid" is established by elimination (the stderr line `gamelib-steampoll: adoption appId N adopted (pid)` goes through eprintln and is not in gamelib.log).

- timestamp: 2026-12-09T19:34
  checked: reachability of "record pending + Steam stopped" on macOS
  found: record written only with Steam running (adoption_tail); Steam quit/crash/force-kill -> pid gone -> cleared at the next 5 s tick (ADOPTION_TICK_MS); GameLib closed while Steam quits -> `boot_rewatch` re-watches stored records and the first tick (5 s after boot) clears; Play with Steam stopped -> ClearAndLaunch. The record's `steamPid` must be > 0 (`PendingRecord::parse`), so a hand-written pid-0 record (which would disable the pid rule) is rejected. Only a window of up to one tick (5 s) after the process exits (plus the same window after boot) shows the page with a pending record and a stopped Steam.
  implication: on macOS the stopped-Steam branch of `run_restart_now` is effectively dead in normal use (race guard only). On Windows and Linux a stopped Steam is never evidence, so the record persists and Restart Steam now takes that branch; UAT test 2 is runnable there.

- timestamp: 2026-12-09T19:36
  checked: the transient Open Steam button path
  found: the signed-in value comes only from the poll's `AdoptionState{signedIn}` event (`AdoptionWatch::tick` -> `emit` when the (adopted, signedIn) pair changes) -> `on_adoption_state` -> `note_signed_in` -> `push_status` -> `steamAdoptionStatusChanged` -> `AdoptionNote.tsx` `signedOut = status?.steamSignedIn === false` swaps "Restart Steam now" for "Open Steam" (and the text for "Sign in to Steam to finish setup"). There is no Steam-exit hook. A stopped Steam yields `signedIn = None` (helper SteamNotRunning -> `cache.signed_in = None`), which the UI does not show as signed out. The false reading comes from the dying Steam process: Steam logs off (LogOff() 19:22:35) while steam_osx is still alive for a few more seconds (exits between the :37 and :42 ticks), and the macOS helper's `BLoggedOn` reads 0. The helper is re-probed only every 15 s (`ADOPTION_HELPER_SIGNED_IN_MIN_INTERVAL_MS`) while signed in, so the flash happens when one of those probes lands in the LogOff-to-exit window; the next tick sees the pid gone and clears the whole block (`installedPending` false -> component returns null).
  implication: the "Open Steam" flash is a spurious signed-out reading of a shutting-down Steam (D-03's signed-out case is for a running Steam at its sign-in screen). It is inferred from code and timing, not captured in a log: `note_signed_in` does not log.

## Resolution

root_cause: |
  (1) Record cleared on quit: `AdoptionWatch::evaluate` in src-tauri/crates/gamelib-steampoll/src/adoption.rs (L541-552) applies the macOS "recorded pid is no longer live" rule to a Steam that is simply stopped. `list_steam_client_pids` answers `Some([])` for a stopped Steam, the helper cannot answer (SteamNotRunning) so it cannot refute, and the watch emits adopted=true (evidence "pid"). `on_adoption_state` then clears the record as ClearCause::AdoptedByWatch and logs "adopted". Steam did not adopt anything (ACF untouched, no rescan, Steam stopped). This is the deliberate Phase 81 macOS model ("Steam not running -> no record, the next Steam start adopts"; same rule in `adoption_tail` and `decide_play_adoption`, pinned by test `on_macos_a_recorded_pid_that_is_no_longer_live_reads_adopted`), so the clearing itself is correct by that design, but it is reported as an adoption and it contradicts the premise Phase 90.4-02 built `start_steam_for_pending_record` on.
  (2) Transient Open Steam: a helper probe lands while Steam is logged off but its process is still alive (LogOff 19:22:35, exit by ~19:22:41); BLoggedOn=0 is emitted as signedIn=false and shown as the signed-out variant until the next tick sees the pid gone and clears the record.
  (3) Because of (1), the macOS stopped-Steam branch is unreachable in normal use (window <= 5 s); UAT test 2 cannot be run on macOS.
fix: ""
fix_direction: |
  Not applied (diagnose only). Decision needed first: which model holds on macOS.
  A (recommended, matches the shipped Phase 81 design): keep clear-on-stop. Re-scope UAT test 2 to Windows or Linux (where a stopped Steam keeps the record and the branch is live) or accept golden-only coverage on macOS; document the macOS branch as a race guard. Fix the spurious signed-out reading (below) and stop calling it "adopted": give the pid rule its own clear cause/evidence in the log (evidence kind is only in eprintln today, not gamelib.log).
  B (if the record should survive a quit on macOS): make the pid rule require a different live Steam (`!live.is_empty() && !live.contains(pid)`), as Windows/Linux already do, and update the pinned test. Then the note text "Steam will restart once when you press Play" is wrong for a stopped Steam (Play would just launch), so it needs a stopped variant, and `adoption_tail` / `decide_play_adoption` should be revisited for consistency.
  For the Open Steam flash (either option): do not surface signedIn=false from a Steam that is shutting down: re-check the pid list after the helper probe and treat a vanished pid as stopped (signedIn None), and debounce a true->false flip by one tick before emitting it.
verification: ""
files_changed: []
