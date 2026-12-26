---
status: diagnosed
trigger: "Phase 90.5 UAT gap G-90.5-5: Launch without Steam on, WazHack (264160) started directly; the operator quit it themselves about 8 s after start; GameLib still pushed the direct-launch-exit-offer-play dialog."
created: 2026-12-21T19:50:00+13:00
updated: 2026-12-21T20:10:00+13:00
goal: find_root_cause_only
---

## Current Focus

hypothesis: CONFIRMED. The offer is decided by "leader ended inside 15 s and no successor showed", which cannot tell a user quit from a failed launch; the one Steam signal that proves the game ran (Steam attaching to our own pid) is read and thrown away.
test: n/a (diagnosis complete)
expecting: n/a
next_action: hand back to the caller (plan-phase --gaps) with root cause, artifacts, missing

## Symptoms

expected: A without-Steam launch is offered Play with Steam only when the launch actually failed; a game the user quit themselves, or one Steam attached to via steam://run, gets no offer.
actual: Operator quit WazHack 7 945 ms after start; 10 s later (19:34:40) the offer-play dialog was pushed and GameLib was raised.
errors: none
reproduction: Launch without Steam on for WazHack (Steam adopted the install), Play, quit the game yourself within 15 s, wait 10 s.
started: first run of UAT test 3 re-test after 90.5-19 (2026-12-21 19:34)

## Eliminated

- hypothesis: WazHack quit or relaunched itself
  evidence: no Steam-created process in the window. console_log 19:34:23 has no `LaunchApp changed task to CreatingProcess` (the 19:35:11 real Steam launch does) and gameprocess_log has no command-bearing line until the 19:35:11 Play with Steam click (PID 94662). Operator says they quit it.
  timestamp: 2026-12-21T20:00:00+13:00
- hypothesis: the follow missed Steam's log because it armed late
  evidence: steam_log::begin marks the byte offset at spawn (direct.rs:1450); the follow's first poll (watch.rs:1280) reads everything appended since, including the 19:34:23 line. The line was read and discarded by the parser, not missed.
  timestamp: 2026-12-21T20:02:00+13:00

## Evidence

- timestamp: 2026-12-21T19:55:00+13:00
  checked: gamelib.log 19:34:22-19:35:13
  found: spawn 19:34:22; `launch process exited 7945 ms after start (on its own)` 19:34:30; follow `early look`, `also watching Steam's game log`; `no successor seen; offering to play` 19:34:40; offer pushed + raise. No exit code and no pid logged.
  implication: path is direct.rs on_exit -> FollowKind::Early -> grace -> offer_play. Nothing between exit and offer asks whether the game ran or who ended it.
- timestamp: 2026-12-21T19:57:00+13:00
  checked: Steam gameprocess_log.txt lines 11618-11622
  found: 19:34:23 `AppID 264160 adding PID 85393 as a tracked process` (no launch command); 19:34:32 `no longer tracking PID 85393, exit code -1`, `Remove 264160 from running list`. console_log: 19:34:23 `ExecuteSteamURL steam://run/264160`, LaunchApp RunningInstallScript -> SynchronizingCloud -> `Game process added : AppID 264160 "", ProcID 85393` -> Completed (no CreatingProcess); 19:34:32 removed. streaming_log: `Adding process 85393 for gameID 264160` plus three windows at 19:34:23.
  implication: Steam attached to the running game process 1 s after start and tracked it, with windows, until it ended. The launch had not failed. Steam's removal lags the real exit by about 2 s and its exit code is always -1.
- timestamp: 2026-12-21T19:59:00+13:00
  checked: steam_log.rs parse_line (L62-70) and module doc (L13-16), D-11 in 90.5-CONTEXT.md
  found: `(!command.trim().is_empty()).then_some(Launched)`: a tracked-process line with no command returns None. The rule (D-11) deliberately makes it "never a claim", which is right for the took-over notice but also hides it as evidence that the game ran.
  implication: the follow's `seen` stays false (watch.rs:1284-1286 needs `running` or `launched`), so on_no_successor survives to the grace.
- timestamp: 2026-12-21T20:01:00+13:00
  checked: direct.rs DirectExit (L373-377, built L1780), early calc (L1461-1463), GameStarted (ports.rs L352-355)
  found: `early = !exit.killed_by_us && elapsed < 15000`. `killed_by_us` is true only when GameLib's own Stop/kill-all ended it. `exit.code` is carried and never read. The spawn pid (`started.pid`, L1535) is available but only `started.stamp` is kept (L1540).
  implication: a user quit is classed "on its own" (the log label is the same); the information needed to match Steam's pid line exists at spawn but is dropped.
- timestamp: 2026-12-21T20:03:00+13:00
  checked: todo 2026-12-06-...-should-offer-to-start-steam, case (b)
  found: design premise "nothing comes back after an early exit = the game failed because it needs Steam"; evidence was one WazHack run that exited at about 5.6 s and whose own RestartAppIfNecessary relaunched it through Steam (that relaunch is a command-bearing line, i.e. the claim path, which works: 19:35:13 claim retracts correctly).
  implication: case (b) infers failure from absence only. A user quit, or a game's own Quit menu, inside 15 s satisfies the same predicate.
- timestamp: 2026-12-21T20:05:00+13:00
  checked: repo for a macOS window-presence probe
  found: none in gamelib-steamlaunch (SteamWindow port only raises Steam's window); no CGWindowList use in steamlaunch.
  implication: "a window was ever shown" needs new code; Steam's streaming_log carries windows only for a pid Steam attached to.

## Resolution

root_cause: |
  The offer-play decision is a pure timing inference. direct.rs:1461-1463 sets `early = !exit.killed_by_us && elapsed < DIRECT_LAUNCH_EARLY_EXIT_MS (15 000, direct.rs:85)`; `killed_by_us` is true only for GameLib's own Stop, so a quit the user made (and a game's own quit) counts as "ended on its own". An early exit then owes the offer to the follow (direct.rs:1495-1511), which pushes it when no successor shows within the 10 s grace (watch.rs:1398-1411, grace at watch.rs:383-400). "Successor" is only a Steam command-bearing launch, a pid under the install folder, or a launcher process, so nothing a quitting user produces can cancel it. The one signal that proves the launch worked is read and discarded: Steam attached to our own pid (gameprocess_log `adding PID 85393`, no command; console_log `Game process added`, no CreatingProcess; streaming_log windows) 1 s after start, and steam_log.rs:62-70 returns None for that line because the D-11 rule makes it "never a claim". The design premise (todo case (b): early exit with nothing coming back = failed launch) is unsound: it treats absence of evidence as failure.
fix: ""
verification: ""
files_changed: []
