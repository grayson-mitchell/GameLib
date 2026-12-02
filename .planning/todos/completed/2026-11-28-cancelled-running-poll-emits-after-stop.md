---
created: 2026-11-28T00:00:00.000Z
title: 'A cancelled RunningPoll task finishes its in-flight probe after stop() and emits from the reset state'
area: steam
severity: minor
platform: any
ready: code
found_by: 'Phase 80 re-review (80-REVIEW.md IN-03), carried by Phase 89 D-09'
files:
  - src-tauri/crates/gamelib-steampoll/src/running.rs
---

## Problem

80-REVIEW.md IN-03: `tokio::select!` races only the branch futures. Once `ticks.tick()` wins, `poll.poll_once().await`
runs to completion even if the token is cancelled meanwhile (running.rs:210-213, 283 at review time; the select is now at
:265-267 and the misleading comment at :340). A `stop()` during a probe is followed by `transition(current)` against
`last_known = 0`, which emits `playing` for the running game after the stop and sets `last_known` again.

Phase 89 D-10/D-11 do not make this impossible: they move the library state and event handling to Rust but leave the
running poll task as it is (89-RESEARCH D-09), so it stays open.

## Fix

In the tick arm, `select!` the probe against `token.cancelled()`, or check `token.is_cancelled()` (or the generation)
before applying `transition`. Correct the comment at :340.

## Resolution (2026-12-03)

Closed by quick 261203-a4n (commit 5f4d42e5e).

- The generation (`State.gen`, bumped by every `start` and `stop`) is checked under the same state lock that the write
  uses: the tick reads the clock, takes the lock, returns if its generation is no longer current, and otherwise writes
  and sends in that one critical section. A `is_cancelled()` check before the write is not enough, because the stop can
  land between the check and the lock. The generation also covers a stop followed by a fast start, which a check of
  "is some run active" would not. The task passes the generation `start` gave it, never one it reads later.
- The probe is also raced against the token, with its own `select!`. That is for liveness: the task ends at the cancel,
  its busy flag is released so a restarted run is not held up, and `cancel_all_and_wait` at exit no longer waits up to
  1 s for a Linux `ps` probe. Dropping the probe is safe, because the runner kills its child on drop. The comment the
  todo names ("stop() can cancel the task mid-probe") was wrong, and is now true and says what it means.
- Goes a little further than the todo asks: frames are sent under the same lock, in the tick and in `release`.
  Otherwise a stop can land between the state write and the second frame, and `playing` follows a stop that has already
  returned. `release` used to decide to republish under the lock and send after it, so a tick that read 0 in between
  sent `done` first. Sending under the lock is safe here: the shell's `emit_frontend` is `AppHandle::emit`, nothing in
  `src-tauri/src` listens for that event in Rust, and `InstallPolls::upgrade` already sends under its poll lock. The rule
  is written on `RunningPoll`: a host must not call back into the poll from `emit_frontend`.
- Five tests, all RED at HEAD: `a_stop_during_the_probe_ends_the_task_and_sends_nothing` (the poll was still listed),
  `exit_does_not_wait_for_a_parked_probe` (`cancel_all_and_wait` answered 1), `a_stopped_runs_late_read_never_reaches_the_restarted_run`
  (the first probe's `1111 playing` went out), `a_stop_between_the_read_and_the_state_write_leaves_the_reset_state`
  (`7000 playing` after the stop) and `no_frame_goes_out_after_stop_has_returned` (`1 playing, stopped, 1 done, 2 playing`).
  The fourth one needs the new one-shot `FakeClock::on_next_read` hook to land the stop between the read and the lock.
  Each part was checked by a hand mutant: the generation check moved before the clock read fails only the fourth; no
  cancel arm on the tick's `select!` fails the first two; the guard dropped before the tick's frames, and then before
  the release's frame, fails the fifth each time. `running` went from 28 to 33 passed, five runs in a row.
- No TS caller stops this poll today (the shell starts it at boot), so what users get now is the shorter exit.
- Run on this Windows host: the Rust tests above, `cargo +1.99.1 clippy -p gamelib-steampoll -p gamelib-steampoll-cli
  --all-targets -D warnings` and `cargo fmt --check` clean. Nothing added is platform-specific, but the macOS and Linux
  legs of `rust-test.yml` were not observed here, and the shorter exit on Linux (a dropped `ps` probe) is proved by the
  gated probe only. Seven tests in four other targets of the crate and its CLI (`adoption`, `dispatch`, `cli`,
  `frozen_parity`) were already red at HEAD on this host and are unchanged. The goldens were compared by running the
  CLI directly with the normal environment: 29 of 29 timelines equal their frozen TS stream before and after, and no
  fixture was edited.
