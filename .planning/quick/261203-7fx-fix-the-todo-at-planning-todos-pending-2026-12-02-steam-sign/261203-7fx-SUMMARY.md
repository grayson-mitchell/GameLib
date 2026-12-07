---
phase: quick-261203-7fx
plan: 01
subsystem: steam-signin
tags: [steam, signin, qr, race, rust]
status: complete
commits: 3
plan_head_before: 101a5446f17786e6212ce15954c19aeb978fd646
plan_head_after: a4ebbf37f2963dc2203d53136feb1d540a55e7cb
key-files:
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/signin.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_qr.rs
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/signin_superseded_poll.rs
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_qr/deltas.json
    - .planning/todos/pending/2026-12-03-steam-credential-poll-or-settle-of-a-superseded-attempt-writes-the-newer-attempts-state.md
  moved:
    - .planning/todos/completed/2026-12-02-steam-sign-in-poll-of-a-superseded-flow-marks-the-newer-attempt-done.md
---

# Quick 261203-7fx: a late status read of a superseded QR flow is dropped

`SignIn::poll_qr` now checks, after its status read and in one hold of the state lock, that its slot is still the
live one by `Arc` identity (`State::is_live`, which `is_current` also uses). A late answer changes no QR state, no
last-logged status and nothing of the newer slot, starts no finalise, and answers from the current QR state. The
finalise starts after the lock is released.

## Commits

| Hash | Subject |
| ---- | ------- |
| 9de446b03 | test(quick-261203-7fx): pin a late status read of a superseded QR flow |
| 6f0ce9b51 | fix(quick-261203-7fx): drop the status read of a QR flow that is no longer live |
| a4ebbf37f | docs(quick-261203-7fx): close the superseded QR poll todo and file the credential-side follow-up |

## Verification (Windows, this machine)

Baseline before any edit (step 0): `cargo test -p gamelib-steamsvc --no-fail-fast`: one failing test,
`golden_client_setup` (`client_setup_answers_and_launches_what_the_typescript_did`: Windows temp paths against the
recorded `<HOME>` paths), unrelated to sign-in. Pinned clippy (`cargo +1.99.1 clippy -p gamelib-steamsvc
--all-targets`): 0 warnings.

RED on the unfixed source (commit 9de446b03 state):
- `signin_superseded_poll`: 3 of 3 failed. Table rows: done answered `{"status":"done"}`, newer QR state left at `done`;
  error `cancelled` answered `error`, state left at `error`; rotated challenge answered the dead URL
  `https://s.team/q/1/synthetic-rotated`, last-logged moved to `waiting`; rejected read moved last-logged to
  `waiting`. Finalising case and sign-out case: late poll answered `{"status":"done"}` instead of `waiting`.
- `golden_signin_qr`: the delta case failed at step 2 (reply `done`, state `done`, last-logged `done`) and step 3.

After the fix: `cargo test -p gamelib-steamsvc --no-fail-fast`: everything passes except the same
`golden_client_setup` failure. `signin_superseded_poll` 3 passed, `golden_signin_qr` 4 passed,
`golden_signin_credentials` 4 passed, `golden_signout` 6 passed. `cargo fmt -p gamelib-steamsvc --check`: exit 0.
Pinned clippy: 0 warnings (equal to baseline). `git diff --name-only 101a5446f` under the golden fixtures: only
`signin_qr/deltas.json`. `pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamSvcSignInQr.oracle.test.ts`:
3 passed. `pnpm -s planning-gates`: 12/12.

Not run: nothing in the plan was skipped. The crate has no platform-gated test.

## Deviations from Plan

**1. [Environment] Build with `-j 2`.** The first baseline `cargo test` died with rustc allocation failures
(`STATUS_STACK_BUFFER_OVERRUN`) from parallel compiles. The baseline, tests and clippy were run with `-j 2`.

**2. [Test shape] Table rows report together.** The first test collects a problem list across all four rows instead
of asserting inside the loop, so a failing row does not hide the next ones (and RED shows every row).

**3. [Attribution] Commit trailer.** The batch brief names `Claude Opus 5.5`; the session's attribution instruction
names `Claude Sonnet 5.5`, which this agent is, so commits carry `Co-Authored-By: Claude Sonnet 5.5`.

Otherwise the plan was executed as written.

## Known Stubs

None.

## Threat Flags

None. The new log line is fixed text and carries no flow id and nothing from the reply.

## Owed

- `graphify update .` was started after the last commit; see the return report for its result.
- The credential-side twin is filed, not fixed:
  `.planning/todos/pending/2026-12-03-steam-credential-poll-or-settle-of-a-superseded-attempt-writes-the-newer-attempts-state.md`.
