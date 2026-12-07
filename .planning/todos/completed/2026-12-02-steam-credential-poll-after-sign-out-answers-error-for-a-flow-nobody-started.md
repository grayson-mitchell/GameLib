---
created: 2026-12-02T06:00:00.000Z
title: "Steam sign-in: after a sign-out the credential state is error while the QR state resets to waiting"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (SignIn::sign_out)
severity: minor
platform: any
ready: code
---

## Problem

The sign-out resets the credential session state to `error` and the QR state to `waiting`, so a credential poll
right after a sign-out answers `error` for a flow nobody started.

Recorded by the 90-05 oracle (`signin_credentials--poll-without-start`) and the 90-04 `signout--*` goldens, and
copied as recorded by 90-11 (D-18).

## If it ever matters

Reset both to `waiting`. The credential poll has no live slot after a sign-out, so only a poll before the first
start of the next attempt can see the `error`.

## Resolution (2026-12-03)

A sign-out now resets both session states to `waiting`, as the todo says, so a credential poll before any start answers `waiting`. Quick 261203-chx, commits 8c13f6e09 (tests) and f0c32772a (fix).

No window can be polling a credential attempt across a sign-out: the one caller of `logoutSteam` is the Login tile, which is behind the modal sign-in dialog, so the reset has no reader that could mistake `waiting` for a live flow. The six `signout` goldens and four sign-in goldens differ from the recordings only in the credential state after a logout; the difference is a rule applied to the recordings and is documented in the three `deltas.json`.

Evidence (run on Windows, `gamelib-steamsvc` with `-j 2`; baseline before this quick: 162 passed, 0 failed). Before the fixes the new and changed tests failed for the planned reasons: `a_poll_answers_done_only_once_the_sign_in_has_settled` ("QR poll: the poll that read done answered {\"status\":\"done\"}"), the two golden replays ("the reply was {\"status\":\"done\"}, the recording says {\"approved\":true,\"status\":\"waiting\"}"), `a_token_write_that_never_answers_ends_the_sign_in` ("QR poll: the poll at the bound answered {\"approved\":true,\"status\":\"waiting\"}"), `a_persona_without_a_name_signs_in_with_the_account_name` ("the poll after the finalise answered {\"status\":\"done\",\"username\":\"\"}"), the sign-out replay ("signin_credentials--poll-without-start step 2: the reply was {\"status\":\"error\"}, the recording says {\"status\":\"waiting\"}"), the failed-start replay ("the call order was [steamcm_signin_credentials_start], the recording says [steamcm_signin_credentials_start, steamcm_signin_cancel]"), and 5 of 25 window cases in `steamLoginPollLifecycle` ("Unable to find an element with the text: QR scanned. Completing sign-in..."). After: the whole crate 166 passed with 0 failed, the shell's `steamsvc_dispatch` tests 49 passed, the four sign-in window test files 65 passed (63 at baseline), the three TS oracle manifest suites 9 passed, `check:ipc-contract`, `codecheck`, `cargo fmt`, clippy (0 warnings) and prettier clean, and the only golden files changed are the three `deltas.json` (no recorded case, no `MANIFEST.json`).

Owed, not run: a real sign-in in the running app, by QR and by phone approval, on any OS, and a real Keychain, Credential Manager or Secret Service that does not answer the write. The stores in the tests are scripted and the clock is paused.
