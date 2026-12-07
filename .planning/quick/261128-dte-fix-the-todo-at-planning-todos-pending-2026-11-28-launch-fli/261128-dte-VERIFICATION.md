---
phase: quick-261128-dte
verified: 2026-11-28T00:00:00Z
status: passed
score: 5/5 must-haves verified
---

# Quick 261128-dte Verification

**Goal:** the launch single-flight table keys by the (runner, app name) pair, not `<runner>:<appName>`; the colon golden case is a documented delta; the todo moves to `completed/`.

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Pair `(a, b:c)` and `(a:b, c)` are two flights, via the table and the ops | VERIFIED | `flights.rs`: `type FlightKey = (String, String)`, `HashMap<FlightKey, Entry>`, private `key_of`. Tests pass: `a_colon_in_a_name_never_makes_two_pairs_one_flight` (lib), `two_pairs_with_one_joined_text_lead_two_flights_through_the_flight_ops` (ops). |
| 2 | Same pair still joins; other behaviours unchanged | VERIFIED | `--lib flights::` 6 passed; `--test single_flight` 15 passed (PRE 13 + 2); `--test funnel` 18 passed; `--lib funnel::` 22 passed |
| 3 | Colon golden case replays as a documented delta; no recorded fixture touched | VERIFIED | `deltas.json` holds the one key `flight-key-is-the-runner-and-app-name-pair`; `golden_single_flight_compared_at_its_floor` and `the_single_flight_deltas_file_records_the_pair_key` pass. `git diff c8e1059d6~1 c8e1059d6 --name-only` lists exactly the 3 planned paths. |
| 4 | Nothing outside the table changed | VERIFIED | `lib.rs`, `ctx.rs`, `run.rs` and `src/backend/launchrust/flights.ts` are not in the commit. The shim sends `{runner, appName}` as two fields. |
| 5 | Todo moved to `completed/` with a Resolution | VERIFIED | `d40ae080f` renames it (39 added, 27 removed lines). No colon todo remains in `pending/`. |

## Removed `key_of` caller sweep

- `src-tauri/` (all crates): the only `key_of` for flights is the private fn in `flights.rs` (lines 50, 154, 203, 358). The other `key_of` hits are unrelated (`gamelib-log`, `store_native`, the `gamelib-knownfix` test helper `sent_key_of`).
- `cargo check --workspace --all-targets` finishes with no errors, only pre-existing lint warnings.
- `gamelib-launch-cli` depends on `gamelib-launch` and still builds.
- `src/` TS: the shim sends the pair as two fields. The only colon-joining is `src/backend/testUtils/fakeLaunchFlightTransport.ts` (`keyOf` returns `${runner}:${appName}`).

## Findings

- WARNING (non-blocking, test double only): `fakeLaunchFlightTransport.ts` still keys its in-memory fake by the colon text. It is never used by production code and so cannot cause a real collision. It would, however, disagree with Rust for a colon-bearing pair, if a TS test ever exercised one. The plan declared the TS side out of scope.
- No anti-pattern markers (TBD/FIXME/XXX) were introduced.

## Behavioral checks run

All four commands were run on this host.

- `cargo test -p gamelib-launch --lib flights::` passed 6.
- `cargo test -p gamelib-launch --test single_flight` passed 15.
- `cargo test -p gamelib-launch --test funnel` passed 18.
- `cargo test -p gamelib-launch --lib funnel::` passed 22.

Clippy and rustfmt were not re-run by me.
