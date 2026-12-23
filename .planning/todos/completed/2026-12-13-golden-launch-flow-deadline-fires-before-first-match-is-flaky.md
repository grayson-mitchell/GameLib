---
created: 2026-12-13T12:00:00.000Z
title: "golden_launch_flow deadline-fires-before-first-match was observed flaky (about 4 of 11 runs)"
area: steam
files:
  - src-tauri/crates/gamelib-steambridge/tests/golden_launch_flow.rs
  - src-tauri/crates/gamelib-steambridge/src/session/launch.rs
severity: minor
platform: any
ready: code
---

## Problem

97-05 saw the `deadline-fires-before-first-match` case of `golden_launch_flow` fail in about 4 of 11 runs. It was not shown
whether the flake predates phase 97. 97-11 changed only `head::run` (a registrant and a token race, no session code) and
the full battery names the same family as known noise (`the_real_deadline_callback_ends_the_launch_and_its_effects_end_the_record`
in `session::launch::tail_tests`), so the two are probably one timing dependence: the real deadline callback racing the
test's own clock.

## Fix

Run the case 50 times at the commit before phase 97 (`git log` for the 96.4 close) to settle whether it predates 97,
then drive the deadline from the paused clock the session monitor replay already uses (`tokio` `test-util`) instead of
the wall clock.

## Observed in 97.3-13 (wire mode deleted)

The flake did not live in the wire mode. After 97.3-13 removed `Mode::Wire`, `golden_launch_flow` failed in 4 of 6 runs
(`a_deadline_that_fires_between_steps_ends_the_launch_and_a_tampered_recording_of_it_fails`: the untampered
`deadline-fires-before-first-match` replay saw no `done` or dialog frame and left the deadline and ledger registrants held;
other runs also failed `the_replayed_cases_run_through_the_op_exactly_as_recorded`). The same file at the 97.3-12 base
failed in 5 of 8 runs, so the flake predates this plan and is the deadline effects' tasks racing `settle()` (64 yields, no
clock move) on this 4-core box. The fix above still stands.

## Same family, noted at the 97.3 close-out (2026-12-18)

The 97.3 cloud run (Linux) also saw `two_sessions` and `session_reactions_rig` in `gamelib-steambridge` fail under load, beside
`golden_launch_flow`. Neither was investigated separately; check both when taking this todo.

## Resolution (2026-12-24)

Fixed in `bf2c96b03f` (99-14): the tests wait for the effect registrants instead of counting yields. Re-run here on macOS:
`golden_launch_flow`, `session_reactions_rig` and `two_sessions` each passed 20 of 20. 99-14 measured 0 of 60 rounds red under heavy
load, against 43 of 60 before. Linux and Windows are for the next CI round (99-26); reopen if one of these is red there.
