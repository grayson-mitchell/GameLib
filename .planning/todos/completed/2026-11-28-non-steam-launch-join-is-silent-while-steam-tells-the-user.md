---
created: 2026-11-28T00:00:00.000Z
title: 'A second Play of a non-Steam game joins silently, while a second Play of a Steam game shows an already-starting notice'
area: launch
severity: minor
platform: any
ready: code
found_by: 'Phase 88.3 plan 88.3-02 recorded it (golden single_flight, launcher_launchSingleFlight against launchDispatch); plan 88.3-04 copied the silent join into run_launch as recorded.'
files:
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src/backend/launcher.ts
  - src/backend/storeManagers/steam/launchDispatch.ts
---

## Problem

The two launch funnels answer a second Play of the same game differently. The non-Steam funnel
(`launchEventCallback` in `launcher.ts`, now `run_launch` in Rust) joins the first launch and only writes the line
`Launch of <app> (<runner>) already in progress; joining it (WR-03)` to `gamelib.log`. The Steam dispatch joins the
same way but also shows the user an "already starting" notice.

The player pressing Play twice on a non-Steam game sees nothing happen, which reads as a dead button for the whole
play session (the flight spans the game's run).

## Fix

Decide whether the non-Steam join should notify too. `LaunchFlights::enter` answers `Join` and leaves the
notification to the caller, so the Rust funnel can show the same notice at its join site.

## Resolution (quick 261128-dtf, 2026-11-28)

**Decision.** The non-Steam join notifies, with the same notice the Steam dispatch shows: the same key
`gamelib:steam.bridge.alreadyLaunching`, the same default text (`This game is already starting. Wait for its window to
open.`), the manager's title for the game, and an OS notification with no window raise and no modal. The key is shared so
the two launch paths cannot drift in wording. Like the Steam dispatch's, it is shown for any join while the flight is
held, and for the funnel that is the game's whole run.

**Change.** `run_launch`'s join arm keeps the WR-03 line, unchanged, then races the join's wait against
`notify_already_starting`. A slow or dead title hook never holds the joiner past its leader, a leader that settles first
needs no notice, and a context with no UI (the CLI) joins silently and asks no title. `title_for` in
`runner/error_handler.rs` is now shared (`pub(crate)`) between the force-uninstall dialog and this notice. No spawn, task
or timer was added.

**Golden.** `golden/single_flight/deltas.json` records `non-steam-join-shows-the-already-starting-notice` beside the
pair-key delta. The launcher replay's context has a tape UI (`TapeUi`, `FunnelRig::ctx_with`), so the notice is compared
at its place right after the WR-03 line, and the four other launcher cases prove no stray notice. No recorded file is
edited. `a_joiner_is_told_the_game_is_already_starting`, `a_joiner_whose_title_never_answers_still_ends_with_its_leader`
and `the_single_flight_deltas_file_records_the_join_notice` pin it.

**`files:`.** `src/backend/launcher.ts` was deleted in `6a42fbb6e`. `src/backend/storeManagers/steam/launchDispatch.ts` is
unchanged: the Steam dispatch keeps its own TS notice through `notifyAlreadyLaunching`.

**Verified.** On the Windows host (commit `0d59b0a1c`): `--test single_flight` 15 to 18 passed, `--test funnel` 18,
`--test stub_game` 15, `--test golden_error_handler` 1 and `--lib funnel::` 22 unchanged, clippy `-D warnings` and
`cargo fmt --check` clean.
