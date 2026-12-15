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
