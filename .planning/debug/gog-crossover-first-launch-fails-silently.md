---
status: diagnosed
trigger: 'G-92.2-2: "I had to press play twice, there was no error message" (Warbreeds, GOG, CrossOver)'
created: 2026-12-18T21:48:00+13:00
updated: 2026-12-18T21:48:00+13:00
---

## Current Focus

hypothesis: confirmed, see Resolution
test: log timeline of both failures (Warbreeds 20:35, Racine 19:38) matched against the launch code
expecting: n/a
next_action: none (find_root_cause_only). Fix planning is the caller's.
bug_class: Bohrbug (every "Updated CrossOver bottle" launch in the logs failed: 2 of 2)

## Symptoms

expected: A Windows GOG game on CrossOver starts from Play on the first press, or says why it did not.
actual: "I had to press play twice, there was no error message"
errors: "Updated CrossOver bottle" -> demo-status nonzero-exit (retry ok) -> "Couldn't get wine path" x2 ->
  "Skipped the GalaxyCommunication dummy" -> gogdl exit 1 -> "Error launching game" (log only)
reproduction: Test 2, gap G-92.2-2 in .planning/phases/92.2-amazon-and-sideloaded-runners/92.2-HUMAN-UAT.md
started: seen on signed build 0.15.6 (6482115cf2, release/v0.15.6), macOS; the code involved is the same on main

## Eliminated

- hypothesis: the outer selection being cleared mid-launch handed winepath/gogdl the wrong settings
  evidence: both setup winepath failures precede "selection cleared"; the gogdl env still lists CX_BOTTLE and
    WINEMSYNC; the stored settings already name CrossOver and this bottle. The clear is a second defect, not the
    cause of exit 1
  timestamp: 2026-12-18
- hypothesis: gogdl, network or GOG auth failure
  evidence: gogdl printed its "Launch command" line; winepath, which does not involve gogdl, failed the same second
  timestamp: 2026-12-18
- hypothesis: CrossOver licence / broken install
  evidence: the retry probe answered licensed at 20:35:17 and the second Play 35 s later ran the game
  timestamp: 2026-12-18

## Evidence

- timestamp: 2026-12-18
  checked: gamelib-launch-2.log 20:35:05-20:35:17
  found: probe ok -> ledger marks gog:1979367321 running (20:35:09) -> "Updated CrossOver bottle" (20:35:12) ->
    probe exit 1 in 39 ms, no output -> retry ok 20:35:17 -> ledger marked again -> winepath empty x2 ->
    "Setup: Finished" -> "selection cleared" -> winepath empty -> gogdl exit 1, all within 20:35:17
  implication: the failures sit inside the setup hook nested in the launch, and just after its retry probe
- timestamp: 2026-12-18
  checked: prior-0.15.6-gamelib.log 19:38 (Racine), 19:45 relaunch
  found: the same sequence line for line (probe exit 1 in 42 ms); the relaunch without a bottle update works
  implication: tied to the first launch that adds the game to its bottle, not to the title
- timestamp: 2026-12-18
  checked: gamelib-gog/src/launch/steps.rs:626-642, gamelib-gog/src/setup.rs (engine_step Purpose::Setup, then
    end_engine_launch), gamelib-engine/src/launch/step.rs:851-877
  found: when prefix_updated, the launch runs GOG setup, which runs a second full engine step for the same key.
    The RF1 stop of the probe's wineserver is gated on `ledger.games_running_in(bottle).is_empty()`; the outer
    step has already marked this game running in this bottle, so the stop is skipped
  implication: the setup's own probe leaves a wineserver without WINEMSYNC for everything that follows
- timestamp: 2026-12-18
  checked: demo_status.rs spec env; wine_cmd/env.rs:361; CrossOver ntdll.so strings (read, not run); earlier
    sessions rf1-crossover-launches-exit-within-two-seconds.md and bridge-head-wineserver-wrong-thread.md
  found: the probe inherits the process env plus CX_BOTTLE only; launch wine runs carry WINEMSYNC=1. ntdll.so holds
    "Server is running with WINEMSYNC but this process is not". Earlier by-hand runs: an msync client meeting the
    probe's server exits 1 with no output
  implication: 39 ms probe exit = probe (no msync) meeting the server `whoami` booted (msync) [inference]; the
    winepath and gogdl exits = msync clients meeting the retry probe's server [reproduced in earlier sessions,
    not re-run here]
- timestamp: 2026-12-18
  checked: gamelib-gog/src/launch/mod.rs:464-467, gamelib-launch runner/error_handler.rs, funnel/run.rs:761-941,
    frontend GamePage handlePlay, GameCard, ConsoleMode LaunchOverlay
  found: a gogdl error is logged and answered false with no dialog; the error handler knows three texts and
    "Process exited with code 1" is none of them; the funnel sends status `done` and returns `error`; all three
    Play callers discard the returned status
  implication: nothing can reach the user on this path
- timestamp: 2026-12-18
  checked: gamelib-launch/src/prepare/wine_begin.rs:238-256, installed_games.rs
  found: the game is written into the bottle's installed_games BEFORE the setup hook runs
  implication: the second Play skips setup (which is why it works), and whatever the failed setup pass should
    have run is never retried

## Resolution

root_cause: |
  Failure (AND): (1) the first launch that adds a game to its CrossOver bottle runs GOG setup inside the launch,
  and setup runs a second engine step whose --demo-status probe boots the bottle's wineserver without WINEMSYNC;
  (2) the stop for that server (RF1, step.rs:859) is skipped because the outer launch already marked this game
  running in the bottle; (3) msync is on for the game, so winepath and `wine <exe>` exit 1 against that server.
  Second defect, same nesting: setup's end_engine_launch drops the outer launch's selection, overlay context,
  ledger entry and watcher/deadline.
  Silence: the GOG launch's error arm only logs, and the renderer ignores the `error` result.
fix: (not applied; diagnose only)
  Direction: do not run a second engine step/end_engine_launch from a setup hook inside a launch (reuse the
  launch's selection); give the gogdl-error arm a dialog (nile/launch/mod.rs:485 has the same arm).
verification: none run. No app, wine or store binary was executed; no source edited.
files_changed: []

## Open

- Nile has the same nesting (gamelib-nile/src/setup.rs:575-618) when fuel.json has PostInstall steps; on macOS
  that setup is reached only from the launch hook. Read from code, not observed (Caravan's launch ran no setup).
- Smallest check still open: a gamelib-engine test with a scripted runner (ledger already holding the key, run
  select_engine_for_launch, assert a `wineserver -k` follows the healthy probe; red today). Live repro, operator
  only (touches the real bottle): remove the game from the bottle's installed_games and press Play once.
