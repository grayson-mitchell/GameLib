---
created: 2026-11-28T00:00:00.000Z
title: 'The launch single-flight key joins runner and app name with a colon, so two different pairs can share one flight'
area: launch
severity: minor
platform: any
ready: code
found_by: 'Phase 88.3 plan 88.3-02 recorded it (golden single_flight, single-flight--the-key-is-runner-and-app-name-joined-by-a-colon); plan 88.3-04 copied it into LaunchFlights as recorded.'
files:
  - src-tauri/crates/gamelib-launch/src/funnel/flights.rs
  - src/backend/launchSingleFlight.ts
---

## Problem

The table is keyed `<runner>:<appName>`, in the TypeScript (`launchSingleFlight.ts`) and in the Rust port
(`LaunchFlights::key_of`). A runner `a` with an app named `b:c` and a runner `a:b` with an app named `c` both key as
`a:b:c`, so the second would join the first's launch.

Runners are a closed set (`legendary`, `gog`, `nile`, `sideload`, `steam`), so only an app name holding a colon under a
runner whose name is a prefix of another could collide, and no such pair exists today. A latent trap, no live
consequence.

## Fix

Key the table by the pair `(runner, app_name)` rather than a joined string. Change the golden case
`single-flight--the-key-is-runner-and-app-name-joined-by-a-colon` with it (it records the collision on purpose).

## Resolution (quick 261128-dte, 2026-11-28)

**Cause.** `LaunchFlights` keyed its table by the joined text `<runner>:<appName>`, as the TS `launchSingleFlight.ts` had. The sidecar ops `launch_flight_begin` and `launch_flight_wait` admit a colon in either name (`run_id` refuses only `/`, `\` and control characters), so the collision could be reached over the op, not only by a future runner name.

**Change.** The table, the release and the guard key by a private `FlightKey` pair (runner, app name), and the public joined-text key function is gone. The funnel, the op handlers and the serial, abandoned, shutdown and sidecar-EOF behaviour are unchanged.

**Golden.** `golden/single_flight/deltas.json` records `flight-key-is-the-runner-and-app-name-pair`, its first delta. The replay compares the colon case's second caller as a leader that stays pending. The event `key` stays the recorded text as a label, and no recorded file is edited. The floor test now checks that the applied deltas equal the documented ones. `a_colon_in_a_name_never_makes_two_pairs_one_flight`, `two_pairs_with_one_joined_text_lead_two_flights_through_the_flight_ops` and `the_single_flight_deltas_file_records_the_pair_key` pin it.

**TS side and `files:`.** `src/backend/launchSingleFlight.ts` was deleted in 88.3-18 (`115270e4e`). The shim `src/backend/launchrust/flights.ts` already sends `{ runner, appName }` as two fields. Its `runner:appName` text is wording and a log label, so nothing on the TS side changes.

**Verified.** On the Windows host (commit `c8e1059d6`): lib `flights::` 6 passed, `single_flight` 15 passed (13 before), `funnel` 18 passed and lib `funnel::` 22 passed (both unchanged), clippy `-D warnings` and `cargo fmt --check` clean.
