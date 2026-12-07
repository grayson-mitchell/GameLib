---
quick: 261128-dtc
verified: 2026-11-28
status: passed
score: 7/7 must-haves verified
---

# 261128-dtc Verification

Status: passed. Rounding decision is executor-made and unconfirmed by the user (flagged, not a gap).

| # | Truth | Evidence |
|---|-------|----------|
| 1 | Total grows by game's 90 s alone under 20/10/60 s pre-launch work | `the_played_time_counts_from_the_launch_hook_not_from_the_pre_launch_work` passes; run.rs tail calls `record_session_end(.., launched_at_ms, finished_ms)` |
| 2 | GOG post counts from launch hook | `the_gog_playtime_post_counts_from_the_launch_hook` passes (args 00:01:30 -> 00:03:00); run.rs post uses `iso_string(launched_at_ms)` |
| 3 | Quit-kill and re-adopt share the instant | `record_session_playtime` has no Play-press parameter; both callers (run.rs quit hook, readopt.rs:472) pass `start_playing_at_ms` only |
| 4 | `firstPlayed` keeps Play instant; record keeps field | `first_played_if_new(.., launch_started_at_ms)`; field retained in SessionFacts/LaunchRecord; no play-time write reads it |
| 5 | Rounds to nearest minute | playtime.rs `.round()`; `the_stored_total_rounds_the_session_to_the_nearest_minute` passes (29s->0, 30->1, 89->1, 90->2, 150->3) |
| 6 | Golden floor holds, delta documented | `golden_funnel_compared_at_its_floor`, `every_delta_has_a_reason_of_its_own`, `the_cases_are_exactly_the_manifest` pass; deltas.json gains `total-played-rounds-to-the-nearest-minute`; no expected/cases/MANIFEST files changed |
| 7 | Todo moved with Resolution section | pending copy gone, completed copy present (bf2553927), Resolution section present |

## Checks run
- `cargo test -p gamelib-launch --test funnel`: 16 passed
- `--test readopt` 17, `--test single_flight` 13, `--test stub_game` 15: all pass
- `cargo fmt --check -p gamelib-launch`: clean

## b9064a3f8 self-containment (from the diff)
It touches only playtime.rs (`floor` -> `round` + docs), deltas.json, and tests/funnel.rs (expected_events reshape, doc bullet, one test). Reverting it alone removes the rounding, the reshape and the delta together, so the golden replay's "every applied delta documented" check stays consistent. The two tests in 1176b1d86 compare the total against `expected_events` output (rounding-agnostic, no hard-coded 2/122), so they stay green. It builds and funnel tests stay green apart from its own test. Self-contained.

## Notes
- Rounding decision (half up vs floor) is unconfirmed by the user; revertable alone via b9064a3f8.
- No gaps found.
