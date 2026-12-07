---
phase: quick-261203-nwv
plan: 01
status: complete
subsystem: steam-signin
tags: [steam, signin, race, steamsvc, steamcm, webauth]
requires: [quick-261203-a4k (State.attempt, begin_attempt, fail_attempt)]
provides:
  - SignIn::install_if_newest (attempt check and slot install in one state-lock hold)
  - Flows::live_ids and the snapshot form of Flows::replace_live
  - webauth Mock::hold (test-only one-shot request gate)
affects: [gamelib-steamsvc sign-in, gamelib-steamcm webauth]
tech-stack:
  added: []
  patterns: [attempt-number check for late async replies, snapshot-before-await replace]
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/signin.rs
    - src-tauri/crates/gamelib-steamsvc/tests/signin_superseded_poll.rs
    - src-tauri/crates/gamelib-steamcm/src/webauth/mod.rs
    - src-tauri/crates/gamelib-steamcm/src/webauth/credentials.rs
    - src-tauri/crates/gamelib-steamcm/src/webauth/mock.rs
    - .planning/todos/completed/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md (moved from pending/)
decisions:
  - A late successful start cancels its own flow by id and answers error; it does not call fail_attempt (the newer attempt owns the state)
  - The CM keeps any flow inserted while a start was in flight (snapshot of live ids taken before the first Web API call), not a start-sequence number, because starts are spawned onto a multi-thread runtime and can be numbered in reverse
metrics:
  duration: ~17 min
  completed: 2026-12-03
  tasks: 3
  files: 6
actuals:
  tokens: 8500
  tasks: 3
  commits: 5
plan_head_before: 2a838541750092e05177cc733d3de6daed8a09c1
plan_head_after: bd5e8418befbe5e8572640959b71eb63e1c33d38
---

# Quick 261203-nwv: A late successful Steam sign-in start no longer takes the newer attempt's flow slot

A QR or credential start whose CM reply lands after a newer start or a sign-out now installs nothing, cancels its own flow by id and answers `error` (`SignIn::install_if_newest`, one state-lock hold). In the CM, a start replaces only the flows of its kind that were live when it began, so an older reply that lands late no longer drops the newer flow.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 RED | `157da6758` | test(quick-261203-nwv): pin a sign-in start that succeeds after a newer start or a sign-out |
| 1 GREEN | `0919c0fa4` | fix(quick-261203-nwv): a sign-in start answered after a newer attempt cancels its flow instead of taking the slot |
| 2 RED | `4a7c61994` | test(quick-261203-nwv): pin a late older sign-in start dropping the newer flow in the CM |
| 2 GREEN | `5ee4cace4` | fix(quick-261203-nwv): a late older sign-in start no longer drops the newer flow in the CM |
| 3 | `bd5e8418b` | docs(quick-261203-nwv): close the late successful sign-in start todo |

## Step 0 baselines (Windows, HEAD `2a8385417`, `-j 2`)

- `cargo test -p gamelib-steamsvc --no-fail-fast`: 166 pre-existing tests passed, 0 failed. The compile reached
  `signin_superseded_poll.rs` after the RED tests had been appended, so this run also holds the two new tests failing
  (10 passed, 2 failed in that file). That run is the Task 1 RED evidence below.
- `cargo test -p gamelib-steamcm --no-fail-fast`: 307 passed, 0 failed, 4 ignored (lib 304 + 3 ignored, 2, 1 + 1 ignored).
- `cargo +1.99.1 clippy -p gamelib-steamsvc --all-targets`: 0 warnings. This baseline was taken against the HEAD
  `signin.rs`: the fix had already been written, so it was parked in the scratchpad and the HEAD copy restored
  (`git show HEAD:...`) until that clippy run finished, then put back.
- `cargo +1.99.1 clippy -p gamelib-steamcm --all-targets`: 0 warnings, taken before any steamcm edit.

## After

- `gamelib-steamsvc`: 168 passed, 0 failed (166 + 2). `signin_superseded_poll` 12 passed (10 + 2). `golden_signin_qr`
  4, `golden_signin_credentials` 5, `golden_signout` 7, `signin_finalise_settles` 3: all at their baseline counts, no
  golden moved, no golden or `deltas.json` edited.
- `gamelib-steamcm`: 309 passed, 0 failed, 4 ignored (307 + 2). `second_qr_start_cancels_first` and
  `a_new_qr_start_keeps_an_unread_done_flow` still pass.
- `cargo fmt -p <crate> --check`: clean for both crates. Pinned clippy: 0 warnings for both (equal to baseline).
- grep gates: `install_if_newest(attempt` 2 in `signin.rs`; `live_ids(FlowKind::` 1 in `mod.rs` and 1 in `credentials.rs`.
- `pnpm -s planning-gates`: 12/12.
- No prettier check: prettier has no Rust parser and `.planning/` is prettier-ignored, as the plan measured.

## TDD evidence (RED lines on the unfixed source)

Task 1 (`signin_superseded_poll`):

- every table row: `the late start answered {"challengeUrl":"https://s.team/q/1/synthetic-a","status":"done"}` (QR A) or
  `{"canApprove":false,"codeType":"email","status":"guard_required"}` (credential A); the view after it named A's flow
  instead of B's; `steamcm_signin_status: the next recorded call is steamcm_signin_cancel with [{"flowId":"flow-qr-a"}],
  the Rust made steamcm_signin_status with [{"flowId":"flow-qr-a"}]` (B's poll read A's flow, A's cancel never made).
- row 3 (credential A enters the settle wait): the view after it had `cred: Error` and `read_failures: 3` on A's slot,
  `the newer attempt's poll answered {"status":"error"}`, `the newer poll made no status read: []`.
- row 6 (B still in flight): `the late start changed the newer attempt's state: ... flow_id: "flow-qr-a" ..., was
  SignInView { session: None, ...}`, and B's poll read `flow-qr-b` where the cancel of `flow-qr-a` was scripted.
- sign-out test: `the late start answered {"challengeUrl":...,"status":"done"}`, `the late start undid the sign-out's
  reset: ... flow_id: "flow-qr-a" ..., was SignInView { session: None, ... sign_out_count: 1 }`,
  `sign-out: steamcm_signin_cancel: recorded, but the Rust never made it`.

Task 2 (`webauth`, 38 passed, 2 failed):

- `an_older_qr_start_answered_late_keeps_the_newer_flow`: `the newer flow: error UnknownFlow`.
- `an_older_credentials_start_answered_late_keeps_the_newer_flow`: `the newer flow: error UnknownFlow` and
  `the newer flow's guard submit: Ok(UnknownFlow)`.

## Deviations from Plan

1. **[Rule 3 - test plumbing] Test-only helpers in `webauth::tests`.** `wait_for_requests` (the bounded ~1 s wait for
   the mock's request count) and `describe` (a status name plus the error reason for test messages, since `FlowStatus`
   has no `Debug` so that tokens are never printed) were added as `pub(super)` helpers in the mod.rs test module, and the
   credentials test calls them through `super::super::tests`. Without `describe`, the RED line read only `error`, not
   `unknownFlow`. The credentials test collects its two checks into `problems`, so the status failure does not hide
   the guard-submit failure. Committed in `4a7c61994`.
2. **Baseline order.** The steamsvc test baseline compiled after the RED tests were written (see Step 0), so it is
   reported as 166 pre-existing passing tests and it is also the RED run. The steamsvc clippy baseline was protected by
   parking the fix and restoring the HEAD `signin.rs` while it ran. No commit was affected.

## Owed / not tested

- **T-nwv-06 (accepted, open):** a newer start whose whole HTTPS round trip finishes before the older start's CM task is
  first polled. The older start then takes its live-ids snapshot after the newer flow is in, and replaces it, exactly as
  before this fix. It needs a runtime starved for a full Web API round trip. Nothing was built for it, per the plan. A
  start-sequence number compared in the CM would not close it: `asyncapi::on_runtime` spawns each start onto a
  multi-thread runtime, so two close starts can be numbered in reverse.
- The lock-hold atomicity of `install_if_newest` (check and write in one hold) has no test of its own.
- Nothing is platform-gated; everything ran on this Windows machine. Not run on macOS or Linux.

## Threat surface

No new surface beyond the plan's threat model. T-nwv-01..04 are mitigated as planned: the slot install is attempt-checked
in one lock hold, the CM snapshot keeps the newer flow, the refused start's flow is cancelled at once (asserted by the
scripted `cancel` in every row and the sign-out test), and both new log lines are fixed text (no flow id, nothing from
a reply). No new task, timer or spawn: the cancel reuses `cancel_flow` (`spawn_detached` under its existing registrant).

## Known Stubs

None.

## Self-Check: PASSED

- Files exist: `signin.rs`, `signin_superseded_poll.rs`, `webauth/mod.rs`, `webauth/credentials.rs`, `webauth/mock.rs`,
  the todo in `completed/`; the todo is gone from `pending/`.
- Commits exist: `157da6758`, `0919c0fa4`, `4a7c61994`, `5ee4cace4`, `bd5e8418b`.
- The three pre-existing unrelated edits (`boot_bounds.rs`, `golden_write_sites.rs`,
  `steamLoginPollLifecycle.test.tsx`) were never staged or touched.
