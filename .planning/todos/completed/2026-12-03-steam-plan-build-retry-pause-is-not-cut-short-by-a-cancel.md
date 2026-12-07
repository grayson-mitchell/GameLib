---
created: 2026-12-03T10:40:00.000Z
title: "Steam plan-build retry pause in Rust is not cut short by a cancel"
area: steam
files:
  - src-tauri/crates/gamelib-steaminstall/src/plan.rs (with_plan_build_retry)
  - src-tauri/crates/gamelib-steaminstall/src/ports.rs (Sleeper)
severity: minor
platform: any
ready: code
status: "CLOSED 2026-12-06 as accepted trivia: a cancel during the 500 ms retry pause is honoured at most 500 ms late. Reopen if it ever causes a real problem."
---

## Problem

The TS `delay` resolved at once when the signal aborted, so a cancel during the 500 ms retry pause took effect
immediately. The Rust pause goes through the `Sleeper` port (so a replay can count it), and `RealSleeper` sleeps the
thread for the full 500 ms. A cancel during the pause is honoured when the pause ends: at most 500 ms late. No CM call is
made after the cancel either way (`plan_build--abort-during-backoff` replays equal).

Introduced by 90.1-12; not a TS behaviour.

## Fix

Give the pause a cancellable wait: a `Sleeper::sleep_until_cancelled(duration, &CancelToken)` (production waits on a
condvar the token signals; the scripted port records and returns), or have `CancelToken` expose a timed wait that the
production sleeper uses.
