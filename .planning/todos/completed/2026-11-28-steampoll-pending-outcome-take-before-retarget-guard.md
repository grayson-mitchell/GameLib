---
created: 2026-11-28T00:00:00.000Z
title: 'The install tick takes pending_outcome before the retarget guards, so an early return drops the outcome'
area: steam
severity: minor
platform: any
ready: code
found_by: 'Phase 80 re-review (80-REVIEW.md A-IN-04), carried by Phase 89 D-09'
files:
  - src-tauri/crates/gamelib-steampoll/src/install_loop.rs
---

## Problem

80-REVIEW.md lists A-IN-04 as "Not fixed": `pending_outcome.take()` still precedes the first retarget guard
(install_loop.rs:706-717 at review time; the `take()` is now in `tick` at :643, the source re-check at :653). If the
retarget guard returns early, the `SteamInstallAppOutcome` taken into the observation is never delivered and the next tick
starts without it.

## Fix

Take the outcome only after the guards pass, or put it back (`*pending_outcome = obs.install_app_outcome.take()`) on
every early return. Add a test that retargets the source between the snapshot and the apply and asserts the outcome is
still pending on the next tick.

## Resolution (2026-12-03)

Closed by quick 261203-a4n (commit 270bd2392).

- The outcome is taken under the poll lock, after both the slot guard and the source guard, right before `install_step`
  (the todo's first option). Every return after the old take was checked: slot gone or a newer generation (the request
  was the old poll's, dropping it is right), the cancel after the step (already applied), and the later returns after a
  new request stored its outcome (it stays in `pending_outcome` for the next tick, as before). Only the source guard
  lost anything that mattered.
- The real effect was more than one lost outcome: the retry's `in_flight` stayed true and nothing else clears it, so the
  InstallApp retry never asked again for that update. A hand-off made while Steam was closed stopped being retried.
- A retarget does not make the outcome stale: it says what Steam answered about the appId and a library path, not
  anything from an ACF root, and the retry it answers lives in `awaiting_update`, which a retarget keeps. A replaced
  update watch does. `upgrade` with `awaitingUpdate` puts a fresh retry in place (nothing in flight, `request_tick` 0),
  and a late outcome would add an attempt to it, or on `Ok` disarm it and move its quiet window back. That was already
  reachable between two ticks at HEAD, and the todo's own fix would have opened it for an upgrade that retargets and
  replaces in one call, which today's loss happens to hide. So `apply_install_app_outcome` now applies an outcome only
  while a request is in flight. A poll has at most one request outstanding, so no id is needed.
- The test the todo asks for, done with the one-shot `FakeClock::on_next_read` hook, which lands a hand-off start with
  source bottle inside tick 4, between the tick's read and its poll lock: `a_mid_tick_retarget_keeps_the_install_app_outcome_for_the_next_tick`.
  RED at HEAD: the retry stayed in flight after tick 5, and forever. Two more cover the replaced watch:
  `an_outcome_is_not_counted_against_a_replaced_update_watch` (RED at HEAD, 3 attempts instead of 2) and
  `a_retarget_that_also_replaces_the_watch_drops_the_old_outcome`, which passes at HEAD by accident and failed with 3
  attempts after the deferred take alone, proving that edit is not enough by itself. The step-level test in
  `tests/update.rs` (`installapp_outcome_without_a_request_in_flight_changes_nothing`) was RED at HEAD too: an `Ok`
  disarmed an idle watch. `install_loop` went from 50 to 53 passed, `update` from 36 to 37.
- Run on this Windows host: the Rust tests above, `cargo +1.99.1 clippy -p gamelib-steampoll -p gamelib-steampoll-cli
  --all-targets -D warnings` and `cargo fmt --check` clean. Nothing added is platform-specific, but the macOS and Linux
  legs of `rust-test.yml` were not observed here. Seven tests in four other targets of the crate and its CLI
  (`adoption`, `dispatch`, `cli`, `frozen_parity`) were already red at HEAD on this host and are unchanged. The goldens
  were compared by running the CLI directly with the normal environment: 29 of 29 timelines equal their frozen TS
  stream before and after, `update-installapp-retry-cadence.json` included, and no fixture was edited.
