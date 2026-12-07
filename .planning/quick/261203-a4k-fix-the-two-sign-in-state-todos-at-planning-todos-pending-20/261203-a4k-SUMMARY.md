---
phase: quick-261203-a4k
plan: 01
subsystem: gamelib-steamsvc sign-in
tags: [steam, sign-in, race, rust]
status: complete
commits: 5
plan_head_before: 1ab4fca43b03e6c3cb667aed4916f5f7cf4f2450
plan_head_after: ade9a76b1f53f5a7fc5796cce50bfbb1963afac2
key-files:
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/signin.rs
    - src-tauri/crates/gamelib-steamsvc/tests/signin_superseded_poll.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_qr.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_credentials.rs
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_qr/deltas.json
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_credentials/deltas.json (new)
---

# Phase quick-261203-a4k Plan 01: the two sign-in state todos Summary

A credential poll or settle wait of a superseded flow now changes nothing of the newer attempt, and a failed
sign-in start (QR or credentials, all four shapes) leaves its state at `error` unless a newer start or a sign-out
has taken over.

## Commits

| Task | Commit | Subject |
| ---- | ------ | ------- |
| 1 RED | 2b8cab490 | test: pin late answers of a superseded credential flow |
| 1 GREEN | b5d0b2c29 | fix: drop the late answer of a credential flow that is no longer live |
| 2 RED | 53ab1a697 | test: pin the session state after a failed sign-in start |
| 2 GREEN | d811fea11 | fix: leave the session state at error after a failed sign-in start |
| 3 | ade9a76b1 | docs: close the two sign-in state todos and file the late successful start |

## What changed in `signin.rs` (for 261203-a4l, which edits `run_finalize` next)

- Added: `SignIn::record_if_live(slot, family, next) -> bool` (one lock hold, never call under the state guard),
  `SignIn::begin_attempt(family) -> u64` (reset and slot drop in one hold, then the cancel), `SignIn::fail_attempt(attempt,
  family)`, and `State.attempt: u64` (moved by every start and by `sign_out`'s reset hold; not in `SignInView`).
- Removed or renamed: `drop_previous` is replaced by `begin_attempt` (renamed, now also resets the state);
  `set_session_state` is removed (nothing called it any more). `is_current` is kept, still used by `run_finalize` and the
  loop head of `wait_settle_loop`. No public item changed.
- `run_finalize`, `finalize`, `read_flow_status`, `resolve_profile`, the body of `poll_qr`, `submit_guard` and
  `sign_out` (apart from `st.attempt += 1`) are untouched.
- `poll_credentials` rewritten in the shape of `poll_qr` (one lock hold from the liveness check through the write; the
  finalise starts after the guard is dropped).
- `finalize_in_background`, the shutdown arm of `wait_settle` and the four write sites of `wait_settle_loop` go through
  `record_if_live`. The flow-error arm logs the flow error only when it wrote, else a fixed-text info line.
- **Golden delta table for 261203-a4l:** `tests/golden_signin_qr.rs` has `DELTAS: &[Delta { id, quick, steps }]`, read by
  `replayed_case` and by the delta test; `tests/golden_signin_credentials.rs` has the same table (one row) and its own
  `replayed_case` and delta test. Add a row there and a key to the family's `deltas.json` (its reason must contain the quick id).

## Tests actually run (Windows, `-j 2`)

- Baseline at `1ab4fca43` (step 0): `cargo test -p gamelib-steamsvc --no-fail-fast` 141 passed, 0 failed; pinned clippy
  `cargo +1.99.1 clippy ... --all-targets` 0 warnings.
- After: full crate 149 passed, 0 failed (141 + 4 + 3 + 1); `signin_superseded_poll` 10 passed, `golden_signin_qr` 4,
  `golden_signin_credentials` 5, `golden_signout` 6; clippy 0 warnings; `cargo fmt -p gamelib-steamsvc --check` clean;
  `pnpm exec jest` on the two oracle tests 2 suites / 6 tests passed; `pnpm -s planning-gates` 12/12.
- Only `signin_qr/deltas.json` and `signin_credentials/deltas.json` changed under `fixtures/golden` (verified by `git diff`).

RED assertions seen (unfixed source):
- Task 1: credential poll rows `done` (answered `{"status":"done"}`, newer state `done`) and `error cancelled` (answered
  `error`, newer state `error`); the finalising test (`left: done, right: waiting`); settle rows `error cancelled` for a
  start with no guard and for a guard submit (newer state `error`, newer poll `error`); the run-out (newer state `error`).
  Rows `waiting`, rejected read and settle `done` passed, as controls.
- Task 2: `a_start_after_a_failed_one_begins_from_waiting` all three rows (poll after the failure answered `waiting`);
  `a_start_that_fails_after_a_newer_start...` only the credential `{"ok": false}` row (newer state overwritten with `error`);
  the sign-out test was a pin. Goldens: `signin_credentials--start-error` step 3, `signin_qr--start-rejects` steps 0-1,
  `signin_qr--start-no-flow` steps 0-3 (state `waiting`, recording says `error`; poll answered `waiting`).

## Remaining assignments to the QR and credential state

`begin_attempt` (reset), `fail_attempt`, `record_if_live`, the fenced part of `poll_qr` and `poll_credentials`, the sign-out
reset in `sign_out`, and the test seam `seed_state`. Nothing else.

## Deviations from Plan

None. One small addition beyond the letter: a `Delta` struct table (`id`, `quick`, `steps`) in both golden files, which is
the "table of id, quick task and steps" the plan asked for.

## Owed / not tested

- The shutdown arm of `wait_settle` has the same guard but no test (the shutdown token is process-wide); the lock-hold
  atomicity has no test of its own.
- Nothing platform-gated, nothing skipped on this host. `graphify update .` was started after the docs commit (see the
  return message for its result).

## Follow-up filed

`.planning/todos/pending/2026-12-03-steam-sign-in-start-answered-after-a-newer-start-takes-its-flow-slot.md`: a start that
succeeds late installs its slot over the newer attempt (needs the CM side, `Flows::replace_live`, too).

## Known Stubs

None.

## Self-Check: PASSED

All five commits exist (`git log 1ab4fca43..HEAD`), both todos are in `completed/` with a Resolution, the follow-up is in
`pending/`, and the files above exist.
