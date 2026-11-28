---
phase: quick-261128-dte
plan: 01
subsystem: gamelib-launch single-flight
status: complete
tags: [rust, single-flight, golden-delta]
commits: 2
plan_head_before: 0b1c6fa8f
requirements: ["quick:261128-dte"]
key-files:
  modified:
    - src-tauri/crates/gamelib-launch/src/funnel/flights.rs
    - src-tauri/crates/gamelib-launch/tests/single_flight.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/single_flight/deltas.json
  moved:
    - .planning/todos/pending/2026-11-28-launch-flight-key-joins-runner-and-app-name-by-a-colon.md -> completed/
---

# Quick 261128-dte: the launch single-flight table keys by the (runner, app name) pair

The table in `flights.rs` now keys a flight by a private `FlightKey = (String, String)` pair. Runner `a` with app `b:c` and runner `a:b` with app `c` are two flights, in the table and over `launch_flight_begin` / `launch_flight_wait` / `launch_flight_end`. The public joined-text `key_of` is gone.

## Commits

- `c8e1059d6` fix: pair-keyed table, golden delta `flight-key-is-the-runner-and-app-name-pair`, replay reshape, three tests (exactly three paths, `deltas.json` the only fixture).
- Second commit (docs): the `git mv` of the todo to `completed/` with its `## Resolution (quick 261128-dte, 2026-11-28)`.

## Counts

| Run | PRE (HEAD 0b1c6fa8f) | RED | GREEN |
|-----|----|----|----|
| `--lib flights::` | 6 | 5 pass, 1 fail (`a_colon_in_a_name_never_makes_two_pairs_one_flight`) | 6 |
| `--test single_flight` | 13 | 13 pass, 2 fail (`golden_single_flight_compared_at_its_floor`, `two_pairs_with_one_joined_text_lead_two_flights_through_the_flight_ops`) | 15 |
| `--test funnel` | 18 | - | 18 |
| `--lib funnel::` | 22 | - | 22 |

Clippy (`cargo +1.99.1 ... -D warnings`) and `cargo fmt --check` exit 0. Guard mutations observed: key_of building the colon text fails the unit test, the floor test and the op-level test; emptying `deltas.json` fails the floor test and the deltas-file test. Both reverted.

## Deviations from Plan

None. `golden/single_flight/deltas.json` was `{}` as expected (dtb reshaped in replay code). No `expected/`, `cases.json` or `MANIFEST.json` byte changed. `npx prettier --check` omitted per the plan (no parser for `.rs`, JSON and todo paths ignored).

## Known Stubs

None.

## Notes

`graphify update .` was run after the code change (it takes several minutes on this host).
