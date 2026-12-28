---
phase: quick-261229-c3j
plan: 01
subsystem: steam-cm
tags: [rust, steamcm, tls, retry, connect]
status: complete
requires: []
provides:
  - "A Steam connect that tries the next server-list address and the next Steam server, bounded in count and time"
affects: [gamelib-steamcm]
key-files:
  created:
    - src-tauri/crates/gamelib-steamcm/src/connect.rs
    - src-tauri/crates/gamelib-steamcm/src/vent_connect_tests.rs
  modified:
    - src-tauri/crates/gamelib-steamcm/src/vent.rs
    - src-tauri/crates/gamelib-steamcm/src/anon.rs
    - src-tauri/crates/gamelib-steamcm/src/lib.rs
    - src-tauri/crates/gamelib-steamcm/Cargo.toml
decisions:
  - "D-01: 3 tries per step, 5 s per try, 12 s for both steps; caller timeouts unchanged and held by compile-time assertions"
  - "D-02: a sent logon is never repeated by the connect"
  - "A CmError::Timeout from inside the anonymous connect is reported as OpFailure::Timeout and connect-timeout"
completed: 2026-12-29
actuals:
  tokens: 10500
  tasks: 2
  commits: 2
commits: 2
plan_head_before: ba5d0c1008
plan_head_after: 74e3050d0726eccd28157a90f3d2b2f6b33d6da7
---

# Quick 261229-c3j: Steam connect retry Summary

Both network steps of a Steam connect (the server list, then the Steam server) now try again at the next address, at most 3 tries each and within 12 s, and the logon is still sent once.

## Cause

A connect had two network steps before any logon, and each was tried exactly once. The seen failure was **most likely** the server-list request to `api.steampowered.com`, not a Steam server as the todo guessed. The logged line is written by the system certificate checker, which the list request uses; the Steam socket uses the bundled web roots, logs nothing and words the error differently. Other requests at start use the same checker and the line names no host, so this is not proven. The line came in the same second and `connect-failed` followed it. Both steps are retried, so the fix does not rest on which one it was.

## Commits

| Task | Commit | What |
| ---- | ------ | ---- |
| 1 | `ad16882320` | `connect.rs` (bounded loop, server order, failure words), `connect_unauth` over the `Dial` trait, local fake servers |
| 2 | `74e3050d07` | `authed_over`, one-logon and expired-certificate tests, compile-time bounds, anonymous timeout mapping |

## Test evidence

Red before the change:

- Task 1, with the new functions given the old behavior (one try, list order as received): 10 failed, 1 passed (`success_on_the_first_try_logs_nothing`, which is also the old behavior). Failed: `a_tls_error_is_found_through_nested_io_errors`, `hosts_come_first_and_repeats_go`, `two_retries_start_at_different_addresses`, `a_failure_then_success_tries_twice_and_logs_one_line`, `a_try_that_never_answers_is_cut_after_five_seconds`, `a_deadline_already_past_runs_no_attempt`, `silent_tries_end_at_the_shared_deadline`, `three_failures_return_the_last_error_and_log_every_cause`, `an_anonymous_connect_gets_past_a_bad_list_answer_and_an_expired_server`, `the_real_dial_refuses_an_expired_certificate`.
- Task 2: `a_connect_that_ends_with_a_timeout_is_reported_as_one` failed.

The other new Task 2 tests passed as soon as they were written, because Task 1 already gave the signed-in connect the loop. Each was then shown to fail under a temporary change, which was removed again:

| Temporary change | Tests that failed |
| ---------------- | ----------------- |
| A failed or silent logon sent a second time | `a_refused_logon_is_sent_once_on_one_server`, `an_unanswered_logon_is_sent_once_and_left_to_the_callers_timeout` |
| One server try only | `a_signed_in_connect_gets_past_an_expired_server` and the anonymous whole-path test |
| No TLS word | `the_list_request_refuses_an_expired_certificate`, the socket test and the anonymous whole-path test |
| `CONNECT_BUDGET` raised to 21 s | the build fails on two of the assertions |

Final tree:

- `cargo test --locked -p gamelib-steamcm`: 333 passed, 0 failed, 4 ignored (the ignored ones need network or an opt-in)
- The new `connect::` and `vent::connect_tests::` tests, run 5 times: 15 passed each time
- `cargo clippy --all-targets --no-deps -- -D warnings`: clean for the host and for `x86_64-pc-windows-gnu`
- `cargo fmt -p gamelib-steamcm -- --check`: clean
- Meta `shellLogCategoryOnly` and `rustSourceRules`: 147 passed
- Certificate guard, including `add_root_certificate` and `tls_certs_merge`: no hits
- steam-vent pin: unchanged; `Cargo.lock`: unchanged (`--locked`)
- No prettier check: only `.rs` and `.toml` sources were written, and `.planning` is ignored by prettier

The full workspace suite was not run (the plan leaves it to the batch).

## Limits

- **Slow links (D-01).** 5 s a try and 12 s in total is less time than the old single try had. This is intended, because a hung server is the case to get past. A link that needs more than 5 s to fetch the list or open the socket now fails.
- **Exit and sign-out during a retry.** The connect has no cancel flag it can reach: the only one is private to the signed-in rebuild loop, and passing it down would change the `CmBackend` trait. So a connect already under way can go on for up to 12 s and can then still send its logon after a sign-out, as the old single try could, over a longer window. The existing generation check closes the late connection, and exit does not wait for it.
- **Result of a hung list request.** When the last try of a step is cut at its bound, the connect returns `CmError::Timeout`, not `Discovery` or `Closed`. Both count as transient, so the rebuild backoff behaves as before.

## Deviations from Plan

- The build folder was `/private/tmp/b2-target-c3j` (set by the batch run), not the plan's `c3j-test` and `c3j-lint`. It was deleted after the checks.
- The Task 2 tests that could not be red first were checked with the temporary changes above.
- All changed source files are in the plan's `files_modified`.

## Known Stubs

None.

## Live checks still open

None of these were run; the app was not started. The failure depends on a bad server at Valve and cannot be produced on demand. One normal start each:

- **Windows** (where it was seen), Steam games installed: `gamelib.log` has `CM logon mode=anonymous reason=product-info` and then `Steam: update check ... pics=ok`. No `CM connect step=` line is the normal case. One with `result=ok` means the fix just worked. One with `failed` names the step and the reasons; keep the log.
- **macOS**: the same start check, then sign in to Steam and press Refresh. The library loads and the log has one `CM logon mode=authenticated` line for it.
- **Linux**: the same start check.
- **Slow link, any OS**: the 5 s and 12 s bounds are shorter than the old single try. A `causes=timeout` line on a slow but working network means they are too tight.
- **Any one OS, optional**: turn the network off, start GameLib, wait 15 s, turn it back on. The window is usable the whole time. If the log has a `CM logon` line from that time, one `CM connect step=server-list failed` line follows it within 12 s.

## Self-Check: PASSED

The created files exist and both task commits are in the branch history.
