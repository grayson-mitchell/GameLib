---
phase: quick-261203-a4n
plan: 01
subsystem: steampoll
tags: [rust, steam, poll, race, installapp, running-poll]
requires: []
provides:
  - "RunningPoll: a stopped run writes no state and sends no frame; the cancelled task ends at the cancel"
  - "InstallPolls: the pending InstallApp outcome survives a mid-tick retarget and answers only a request in flight"
  - "FakeClock::on_next_read, a one-shot hook that lands another caller between a tick's read and its lock"
affects: [gamelib-steampoll]
key-files:
  modified:
    - src-tauri/crates/gamelib-steampoll/src/testing.rs
    - src-tauri/crates/gamelib-steampoll/src/running.rs
    - src-tauri/crates/gamelib-steampoll/src/install_loop.rs
    - src-tauri/crates/gamelib-steampoll/src/update.rs
    - src-tauri/crates/gamelib-steampoll/tests/running.rs
    - src-tauri/crates/gamelib-steampoll/tests/install_loop.rs
    - src-tauri/crates/gamelib-steampoll/tests/update.rs
  moved:
    - .planning/todos/pending/2026-11-28-cancelled-running-poll-emits-after-stop.md -> completed/
    - .planning/todos/pending/2026-11-28-steampoll-pending-outcome-take-before-retarget-guard.md -> completed/
decisions:
  - "The generation is checked under the state lock the write uses, not a cancel check before it"
  - "Frames go out under the state lock, in the tick and in release"
  - "An InstallApp outcome applies only while a request is in flight"
metrics:
  tasks: 3
  completed: 2026-12-03
status: complete
actuals:
  tasks: 3
  commits: 3
plan_head_before: 47123f79e9926d393df61fc7bfc7249a302096d5
plan_head_after: 8cf6e5062460a5141c4e2f29314062665ee418a1
commits: 3
---

# Phase quick-261203-a4n Plan 01: Steam poll loop races Summary

A stopped Steam running poll now writes no state and sends no frame, and a mid-tick retarget no longer loses the pending
InstallApp outcome (which also left the update retry stuck with `in_flight` set).

## Commits

| Task | Commit | Subject |
| ---- | ------ | ------- |
| 1 | 5f4d42e5e | fix(quick-261203-a4n): a stopped Steam running poll writes no state and sends no frame |
| 2 | 270bd2392 | fix(quick-261203-a4n): a mid-tick retarget no longer loses the InstallApp outcome |
| 3 | 8cf6e5062 | docs(quick-261203-a4n): close the two Steam poll loop todos |

## What changed

**Running poll (running.rs).** `poll_once` reads the current generation and calls a private `poll_as(gen)`. The spawned
task passes the generation `start` gave it. After the probe, `poll_as` reads the clock, takes the state lock once, returns
if `st.gen != gen`, applies `State::transition(current, now)` and sends the frames before the guard drops. `release`
reads the clock before the lock and sends its republished `playing` under the lock too. The task loop's second `select!`
(biased, cancel first) races `poll_as(gen)` against the token, so a cancel ends the task, releases the busy flag and no
longer holds `cancel_all_and_wait` for a parked probe. The wrong comment at the busy flag is corrected and the lock rule
is written on `RunningPoll`.

**Install loop (install_loop.rs, update.rs).** The observation is built with no outcome; `pending_outcome.take()` runs
under the poll lock after the slot and source guards, right before `install_step`. `apply_install_app_outcome` goes on
only when the retry is armed and has a request in flight.

**Test double (testing.rs).** `FakeClock` has named fields and `on_next_read(hook)`: the hook runs once inside the next
`now_ms`, with nothing of the clock locked. `Default`, `new`, `set`, `advance` are unchanged.

## Emitter check (frames are now sent under the state lock)

No emitter reachable from `RunningPoll` takes the state lock or blocks on anything that does.

- `PollHost` implementations: the shell's `ShellPollHost` (`src-tauri/src/steampoll_dispatch.rs`), whose `emit_frontend`
  calls `TauriFrontendEmitter::emit`, which is `AppHandle::emit(FRONTEND_MESSAGE_EVENT, payload)` and nothing else; the
  CLI's `ReplayHost` (pushes to its own log mutex); `RecordingHost` and the test no-op hosts. None calls back into
  `RunningPoll` (`hold`, `release`, `start`, `stop`, `last_app_id`).
- `AppHandle::emit` would only re-enter through a Rust listener on `frontend_message`. `grep` for `.listen(`,
  `listen_any`, `listen_global` and `.once(` over `src-tauri/src` and the crates finds none registering for it, and
  `FRONTEND_MESSAGE_EVENT` appears only at the two emit sites (`steampoll_dispatch.rs`, `sidecar.rs`) and its constant.
  The webview delivery inside `emit` does not wait on GameLib state.
- The shell's own callers of the poll (`dispatch.rs` ops `hold`, `release`, `start`, `stop`, `last_app_id`) run on the
  sidecar RPC threads, not from `emit_frontend`.
- Residual risk: a future host that calls back into the poll from `emit_frontend`, or a Rust listener added on
  `frontend_message`, would deadlock. The rule is documented on `RunningPoll`. This is a code reading plus a grep; the
  real shell was not run here.

## RED results (observed at HEAD before the fix)

`running` at HEAD with the new tests: 28 passed, 5 failed.

- `a_stop_during_the_probe_ends_the_task_and_sends_nothing`: "the cancelled task must end at the cancel, not when its
  probe answers" (the poll was still listed).
- `exit_does_not_wait_for_a_parked_probe`: `left: 1, right: 0`, "no poll may still be running at the deadline".
- `a_stopped_runs_late_read_never_reaches_the_restarted_run`: "the stopped run's answer must send nothing".
- `a_stop_between_the_read_and_the_state_write_leaves_the_reset_state`: `restart=false: [("7000", "playing")]`.
- `no_frame_goes_out_after_stop_has_returned`: `left: ["1 playing", "stopped", "1 done", "2 playing"]`, right
  `["1 playing", "1 done", "2 playing", "stopped"]`.

Install loop at HEAD with the new tests: `install_loop` 51 passed, 2 failed (the mid-tick retarget test: still in flight
after tick 5; the replaced-watch test: 3 attempts, not 2); `update` 36 passed, 1 failed (the `Ok` disarmed an idle
watch). After the deferred take alone: `install_loop` 51 passed, 2 failed (`an_outcome_is_not_counted_against_a_replaced_update_watch`
and `a_retarget_that_also_replaces_the_watch_drops_the_old_outcome`, both 3 attempts instead of 2): the proof that edit
1 is not enough alone. After both edits: 53 and 37 passed.

## Mutants (hand edits, undone)

| Mutant | Result |
| ------ | ------ |
| (a) generation check moved before the clock read, outside the lock | only `a_stop_between_the_read_and_the_state_write_...` fails (1 failed) |
| (b) cancel arm of the second select dropped | `a_stop_during_the_probe_...` and `exit_does_not_wait_...` fail (2 failed) |
| (c1) guard dropped before the tick's frames | `no_frame_goes_out_after_stop_has_returned` fails |
| (c2) guard dropped before the release's frame | `no_frame_goes_out_after_stop_has_returned` fails |

## Tests actually run (Windows host, `-j 2`)

- `cargo test -p gamelib-steampoll --test running`: 33 passed, five runs in a row (HEAD 28).
- `--test install_loop --test update`: 53 and 37 passed (HEAD 50 and 36).
- `cargo test -p gamelib-steampoll -p gamelib-steampoll-cli --no-fail-fast`: the same seven failures as the base commit
  47123f79e, nothing else. Base run (before any edit): `adoption` 1 (`on_windows_a_changed_steam_pid_is_never_adopted`),
  `dispatch` 1 (`uninstall_and_running_ops`), `cli` 4 (`every_shipped_timeline_replays`,
  `replay_of_grace_expiry_is_non_empty_and_deterministic`, `replay_renders_notifications_through_the_catalog`,
  `replay_strips_temp_paths_and_seq`), `frozen_parity` 1 (`rust_replay_equals_frozen_ts_streams_except_ledgered_records`).
  The same seven after Task 1 and after Task 2.
- Replay comparison (CLI run with the normal environment): `29 equal, differ: ` before and after both fixes. The plan
  recorded `25 equal` with four `uninstall-*` names at 1ab4fca43; sibling item a4m (HEAD 47123f79e) moved those four, so the
  baseline here is 29 of 29. `update-installapp-retry-cadence.json` and every `running-*` / `install-*` / `update-*`
  timeline stay equal. `git diff 1ab4fca43 -- tests/fixtures` is empty; `divergences.json` untouched.
- `cargo +1.99.1 clippy -p gamelib-steampoll -p gamelib-steampoll-cli --all-targets -- -D warnings`: clean at the base
  commit, after Task 1 and after Task 2. `cargo fmt -p gamelib-steampoll -- --check`: clean.
- `pnpm planning-gates`: `12/12 planning gates passed.` No prettier check: the `.rs` paths have no prettier parser (rustfmt
  is the formatter check) and `.planning/**` is prettier-ignored.
- `graphify update .` run.

## Deviations from Plan

**1. [Order] The running fix was written before the RED tests.** I wrote the GREEN `running.rs` first by mistake, then
saved it aside, restored the HEAD file with `git show HEAD:... > file`, wrote the tests, recorded the five RED failures
above, and restored the saved file. No effect on the committed result; the RED lines are from real runs at HEAD.

**2. [Baseline] The replay baseline is 29 equal, not 25 equal.** Not a code deviation: a4m landed first. The plan's
intent (the line before equals the line after, and no running-/install-/update- name differs) holds.

The deleted-line checks, test counts and mutants otherwise match the plan. No fixture or golden was edited.

## Owed

- The macOS and Linux legs of `rust-test.yml` were not observed (where `frozen_parity` and `cli` also run for real).
  Nothing added is platform-specific.
- The shorter exit on Linux (a `ps` probe dropped at the cancel) is proved by the gated probe only, not by a live run.
- The seven already-red tests on this Windows host are unchanged and were not investigated here.

## Known Stubs

None.

## Threat Flags

None. No new endpoint, auth path, file access or schema change. T-261203a4n-02 (sending under the state lock) was
mitigated as described in the emitter check.

## Self-Check: PASSED

- Commits 5f4d42e5e, 270bd2392 and 8cf6e5062 exist on `main`.
- `src-tauri/crates/gamelib-steampoll/src/{testing,running,install_loop,update}.rs` and the three test files are
  modified in those commits; both todos are in `.planning/todos/completed/` with a `## Resolution (2026-12-03)` section
  and absent from `pending/`.
