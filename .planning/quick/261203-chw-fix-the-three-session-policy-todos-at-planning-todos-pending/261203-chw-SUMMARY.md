---
phase: quick-261203-chw
plan: 01
subsystem: steam
tags: [steam, session-policy, sign-in-verdict, gamelib-steamsvc, golden-deltas]
requires: []
provides:
  - "gamelib-steamsvc session policy sends every credentialsMissing change as a fenced verdict; the owner alone writes the flag"
  - "signed_out marker that refuses a stored-token acquire during a sign-out"
  - "a refused logon with no detail is remembered as {message: unknown}"
affects: [steam-sign-in, sign-in-probe-owner]
tech-stack:
  added: []
  patterns: ["verdict-not-write: the policy sends, the owner sets", "epoch captured at acquire start, not at logon start"]
key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/session_verdict_owner.rs
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/session/deltas.json
    - .planning/todos/pending/2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/session.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_session.rs
key-decisions:
  - "The owner writes the flag; the session policy writes no config key"
  - "Every call sends its verdict; the owner drops one that changes nothing"
  - "A sign-out in progress refuses a stored-token acquire (signed_out marker, under the epoch lock)"
  - "A refusal with no usable detail is kept as unknown with no eresult and judges nothing"
requirements-completed: []
duration: not recorded
completed: 2026-12-03
status: complete
commits: 7
plan_head_before: 4c9fe33889d15bdd2bfc8ea4a552dfbb366cac56
plan_head_after: 35fe9886aa90623ccda8990188fecc50c77c24f9
actuals:
  tasks: 3
  commits: 7
---

# Phase quick-261203-chw Plan 01: Session policy verdicts Summary

The Steam session policy now sends an absent token as one epoch-fenced `Verdict(Expired)` and an open session as one `Verdict(Healthy)`, and writes no config key itself. A sign-out in progress refuses a stored-token acquire, and a refused logon with no detail is remembered as `unknown`.

## Commits

| Step | Hash | Message |
|---|---|---|
| T1 RED | `c927ac826` | test: pin an absent Steam token as a verdict for the flag's owner |
| T1 GREEN | `7230ccf72` | fix: an absent Steam token is a verdict, and a running sign-out judges nothing |
| T2a RED | `147b2d654` | test: pin an open Steam session as a healthy verdict for the flag's owner |
| T2a GREEN | `0b07a9e6e` | fix: an open Steam session sends a healthy verdict instead of deleting the flag |
| T2b RED | `e666337b2` | test: pin a refused Steam logon that carries no detail |
| T2b GREEN | `8820d0f21` | fix: a refused Steam logon with no detail is remembered as unknown |
| T3 | `35fe9886a` | docs: close the three Steam session policy todos and file the push-order finding |

## RED evidence (each failed for the planned reason before its fix)

Task 1:
- `an_absent_token_sends_one_expired_verdict_and_writes_nothing_itself`: `left: []  right: [Verdict(Expired)]`
- `a_verdict_that_a_sign_in_or_a_sign_out_overtook_is_not_sent`: `SignIn during the token read: the policy wrote to the config document itself` (the flag was in the document)
- `an_acquire_that_starts_while_a_sign_out_runs_reads_no_token_and_judges_nothing`: `slot empty  left: Refused(TokenAbsent)  right: Refused(NotSignedIn)`
- golden replay: `session--token-absent-sets-credentials-missing step 0 (acquireAuthenticated): the sign-in changes were [], the recording says [Verdict(Expired)]` and `the owner judged the verdicts [], the recording says ["latched"]`

Task 2, open session:
- `an_open_session_sends_one_healthy_verdict_and_deletes_nothing_itself`: `left: []  right: [Verdict(Healthy)]`
- overtaken test, first connection-check row: `SignIn during steamcm_session_status: the policy wrote to the config document itself` (the seeded flag was gone from the document)
- golden replay: `session--ensure-connected-open step 0 (ensureConnected): the sign-in changes were [], the recording says [Verdict(Healthy)]` and `the owner judged the verdicts [], the recording says ["cleared"]`

Task 2, refusal without a detail:
- `a_refused_logon_without_a_detail_is_remembered_as_unknown_and_judged_as_nothing`: `no logonFailure member: the kept failure  left: None  right: Some(("unknown", None))`
- golden replay: `session--logon-rejected-without-detail step 1 (getLogonFailure): the result was {"failure":null}, the recording says {"failure":{"message":"unknown"}}`

Where a test loops over rows, the loop stops at the first failing row, so the later RED rows (the other connection-check rows, the other refusal shapes) were not individually seen failing; they were seen passing after the fix.

## Tests run

- Baseline before any edit: `cargo test -j 2 -p gamelib-steamsvc --no-fail-fast` 156 passed, 0 failed.
- After: the same command 162 passed, 0 failed (5 in `session_verdict_owner`, 1 new in `golden_session`; 23 test binaries).
- The Task 1 verify set (`session_verdict_owner` 3, `golden_session` 8, `golden_signout`, `golden_refresh`, `session_signout_during_token_read`, `signin_token_store_failure`): 0 failed.
- `cargo fmt -p gamelib-steamsvc --check`: clean.
- `cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets`: no warning.
- `cargo test -j 2 --bin gamelib-shell steamsvc_dispatch`: 49 passed, 0 failed.
- jest `signInFrames.test.ts` + `verdict.test.ts`: 84 passed. jest `steamSvcSession.oracle.test.ts` + `signInFrames.test.ts`: 23 passed.
- No-config-write gate over `session.rs` (comment lines stripped): exit 0, no output.
- Golden gate: the only path under `tests/fixtures/golden` in this task's commits is `session/deltas.json`.
- `python .planning/todos/todo-frontmatter-gate.py`: OK, 82 pending todos. `pnpm -s planning-gates`: 12/12 passed.
- Not run: the plan's claim that the sign-out test still fails with the marker removed (measured by the planner, not re-measured here).

## Deviations from Plan

None - plan executed as written. Small choices within the plan: the overtaken test asserts only that the acquire is not granted for the two token-read rows (it does not pin which refusal), because the plan names none; the donor assertions for `session--ensure-connected-open` also check that the donor's seed holds no flag, which is the reason its recorded word is `unchanged`.

## Known Stubs

None.

## Threat Flags

None. The only new frame traffic is the existing label-only `steamSignInChanged` verdict.

## Open items

- `2026-12-03-sign-in-outcome-push-overtakes-the-expired-flag-push.md` filed (renderer or shell work). Every claim in it was checked against the code; none was seen in the running app.
- Owed, not run: an empty Keychain slot on a signed-in account in the running app, on any OS.
- `graphify update .` was started after the last commit; see the report for its result.

## Self-Check: PASSED

Created files exist (`session_verdict_owner.rs`, `session/deltas.json`, the new pending todo, the three completed todos); all seven commit hashes are in `git log` after `4c9fe3388`.
