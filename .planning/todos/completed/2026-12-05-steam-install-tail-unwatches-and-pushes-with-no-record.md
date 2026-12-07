---
created: 2026-12-05T12:00:00.000Z
title: "Steam install tail unwatches and pushes adoption status when there is no record to clear"
area: steam
files:
  - src-tauri/crates/gamelib-steamlaunch/src/adoption.rs (adoption_tail)
severity: minor
platform: any
ready: code
---

## Problem

InstallApp ok, an already-adopted reading and no Steam pid each send `steampoll_adoption_unwatch` and a status push even with no record. Redundant poll calls and frames. The Rust keeps them (D-18).

Source: 90.2-04 quirk 6; cases `adoption--install-tail-installapp-ok-no-record`, `-already-adopted-no-record`, `-no-steam-pid-clears`. Filed by 90.2-27 (D-18: quirks are filed, never fixed in the port).

## Fix

Skip the unwatch and the push when no record exists; re-record the three cases.


## Resolution 2026-12-08

Fixed in 90.4-01. `adoption_tail` now clears through the new `clear_if_recorded`, which sends the unwatch and the status push only when the store holds a record for the app. Presence is the raw stored value (`pending_adoption(..).is_some()`), not `read_pending`, so a malformed stored record is still cleared; with nothing stored the tail logs `no pending adoption for <appId> to clear (<cause>)` and does nothing else. Two cases changed, not three: `adoption--install-tail-installapp-ok-no-record` and `-already-adopted-no-record` lost the unwatch and the push. `-no-steam-pid-clears` is unchanged because its seed holds a record, so its unwatch and push are correct. New tests in `tests/adoption_record.rs`: `a_malformed_stored_record_is_still_cleared_at_install_end` and `install_end_with_no_stored_record_sends_no_unwatch_and_no_status_push`. Delta lines are in `golden/adoption/deltas.json`.
