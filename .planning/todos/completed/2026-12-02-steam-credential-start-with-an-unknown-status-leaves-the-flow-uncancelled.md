---
created: 2026-12-02T06:00:00.000Z
title: "Steam sign-in: a credential start reply with a flow id but an unknown status opens a flow that is never cancelled"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (SignIn::start_credentials)
severity: minor
platform: any
ready: code
---

## Problem

A `signin_credentials_start` reply with a `flowId` but a status that is neither `guardRequired` nor `waiting` (such
as `denied`) is treated as a failure with no flow cancel, so the flow it opened is left to its own deadline.

Recorded by the 90-05 oracle (`signin_credentials--start-error`) and copied as recorded by 90-11 (D-18).

## If it ever matters

Fire the flow cancel on that path. The CM drops an unattended flow at its own deadline (120 s / 180 s), so the cost
is a flow that lingers, not a leak.

## Resolution (2026-12-03)

A failed start whose reply names a flow now cancels that flow, by its id. Quick 261203-chx, commits 8c13f6e09 (tests) and f0c32772a (fix).

Today's CM client never answers such a status (its credential start answers `guardRequired` or `waiting` only), so the todo's case is reached by a CM that answers more, not by a real sign-in. The same gap in the QR start was reachable: a reply with a flow id and an empty challenge URL (protobuf's empty default) failed the start and left the flow polling Steam for 120 s. It is the same line and the same fix, so both are closed here.

Evidence (run on Windows, `gamelib-steamsvc` with `-j 2`; baseline before this quick: 162 passed, 0 failed). Before the fixes the new and changed tests failed for the planned reasons: `a_poll_answers_done_only_once_the_sign_in_has_settled` ("QR poll: the poll that read done answered {\"status\":\"done\"}"), the two golden replays ("the reply was {\"status\":\"done\"}, the recording says {\"approved\":true,\"status\":\"waiting\"}"), `a_token_write_that_never_answers_ends_the_sign_in` ("QR poll: the poll at the bound answered {\"approved\":true,\"status\":\"waiting\"}"), `a_persona_without_a_name_signs_in_with_the_account_name` ("the poll after the finalise answered {\"status\":\"done\",\"username\":\"\"}"), the sign-out replay ("signin_credentials--poll-without-start step 2: the reply was {\"status\":\"error\"}, the recording says {\"status\":\"waiting\"}"), the failed-start replay ("the call order was [steamcm_signin_credentials_start], the recording says [steamcm_signin_credentials_start, steamcm_signin_cancel]"), and 5 of 25 window cases in `steamLoginPollLifecycle` ("Unable to find an element with the text: QR scanned. Completing sign-in..."). After: the whole crate 166 passed with 0 failed, the shell's `steamsvc_dispatch` tests 49 passed, the four sign-in window test files 65 passed (63 at baseline), the three TS oracle manifest suites 9 passed, `check:ipc-contract`, `codecheck`, `cargo fmt`, clippy (0 warnings) and prettier clean, and the only golden files changed are the three `deltas.json` (no recorded case, no `MANIFEST.json`).

Owed, not run: a real sign-in in the running app, by QR and by phone approval, on any OS, and a real Keychain, Credential Manager or Secret Service that does not answer the write. The stores in the tests are scripted and the clock is paused.
