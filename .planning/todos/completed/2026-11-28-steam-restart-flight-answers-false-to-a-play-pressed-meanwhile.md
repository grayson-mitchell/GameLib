---
created: 2026-11-28T00:00:00.000Z
title: 'A Play pressed during a Steam restart for adoption is answered false, the same answer as a launch that failed'
area: launch
severity: minor
platform: any
ready: code
found_by: 'Phase 88.3 plan 88.3-02 recorded it (golden single_flight, adoptionStatus--restartsteamnowforadoption); plan 88.3-04 replays it over LaunchFlights unchanged.'
files:
  - src/backend/storeManagers/steam/adoptionStatus.ts
  - src-tauri/crates/gamelib-launch/src/funnel/flights.rs
---

## Problem

`restartSteamNowForAdoption` leads a flight under the app's key and resolves `false` when it records no recent game.
A Play pressed while that restart runs joins the flight and receives the leader's value, `false`, which is also the
answer of a launch that failed. The restart and the Play are different things sharing one key.

By design (the restart has no recent game to record), but the player gets the failure answer for a Play that was
never attempted.

## Fix

Give the restart its own key (a different flight name) or let a join distinguish a restart leader from a launch
leader, so a Play during a restart is answered with its own result. `LaunchFlights::enter` is keyed by a plain runner
string, so the Steam dispatch can lead under any name.

## Resolution (quick 261128-dtg, 2026-11-28)

**Cause.** `restartSteamNowForAdoption` led `('steam', appId)` and settled the boolean `false`. A Play that joined it
received that `false`, and `handleLaunch` and the deep link reported `{ status: 'error' }` for a launch that was never
attempted. A restart whose own work threw ended the flight with the glue's `{ rejected: true }`, so a joined Play
rejected instead.

**Decision.** Of the todo's two options, the join tells the leaders apart and the restart keeps the shared key. An own
key would let a Play lead `('steam', appId)` during the restart. Its restart-on-Play gate inside `game.launch()` would
then start a second quit-and-relaunch while the pending record is still stored, which is what T-81-28 forbids.

**Change.** The restart settles `STEAM_RESTART_FLIGHT_VALUE` (`{ steamRestart: true }`, in `restartFlightValue.ts`), a
value no launch settles, and its flight body never rejects: a failed restart still settles that value and still answers
`error`. Both Steam dispatchers now enter through `enterSteamFlight`. A Play or one-shot that receives the restart value
enters the flight again, silently (one already-starting notice per press), and answers its own launch result: `true`
with one recent-game write when the launch starts, `false` with none when it does not. A Play that joins a Play is
answered by that Play and never enters again. T-81-28 holds: one `steam://exit`, and no Play body runs while the restart
is in flight. The restart's own answers are unchanged. No timer, watcher or boot work was added.

**Rust and the golden.** No Rust change. `LaunchFlights` holds a value, not a status, `launch_flight_end` takes any JSON
`result`, and `launch_flight_wait` answers it verbatim. The golden case
`adoptionStatus--restartsteamnowforadoption-d-02-...-t-81-28` (its id is the kept jest title) pins the table, three
begins and the leader's value to every joiner, and still replays as recorded: `--test single_flight` 18 passed before
and after. No delta was added, since no replayed outcome changed.

**`files:`.** `adoptionStatus.ts` changed. `gamelib-launch/src/funnel/flights.rs` is unchanged, for the reason above.

**Verified.** adoptionStatus 52 to 55 passed (57 total, plus the same two win32-only failures before and after),
launchDispatch 16 to 21 passed, and the four guard suites (flights.shims, steamFlows, engineWineShimSchedule,
launchPortComplete) unchanged at 399 passed. tsc, eslint (no warnings) and prettier clean. Commits `a982b9bd5` and
`e40dfc601`.
