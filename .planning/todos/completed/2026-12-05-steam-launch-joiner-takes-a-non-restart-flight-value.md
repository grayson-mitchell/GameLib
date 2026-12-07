---
created: 2026-12-05T12:00:00.000Z
title: "Steam launch: a joiner adopts a non-restart value from the flight it joined and never launches"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/play.rs (the joiner's answer)
severity: minor
platform: any
ready: code
---

## Problem

If the flight a Play joined settles with a value other than the restart marker, that value becomes the Play's answer and its own launch never runs. Unreachable today (Restart Steam always settles `STEAM_RESTART_FLIGHT_VALUE`), but nothing pins it shut. The Rust keeps it (D-18).

Source: 90.2-02 quirk 3; case `launch--restart-flight-settles-a-boolean`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Make a joiner of a restart-tagged flight relaunch on any settle, or assert the value shape; re-record the case.

## Resolution 2026-12-08

Kept as is, pinned by tests in 90.4-02; no behaviour change. The joiner's rule in `play.rs` stays: a joiner cannot tell a restart flight from a Play flight, and a leader handing off to the bridge settles non-boolean values, so re-entering on any other value would double-launch. The case is unreachable because `restart_now` has one exit that always settles `restart_flight_value()` (the unwind guard from review WR-01 settles the same value).

Pinned by `every_recorded_restart_now_flight_settles_the_restart_value` (every recorded restart press that began a flight ended it with that value) and `a_restart_now_cancelled_by_exit_still_settles_the_restart_value` (GameLib exiting mid-wait still settles it), both in `src-tauri/crates/gamelib-steamlaunch/tests/restart_probe.rs`. They are the guard for any later edit of the `flights.end` line in `restart_now`; with that line changed to settle `true` the cancelled test and every scripted restart replay fail.
