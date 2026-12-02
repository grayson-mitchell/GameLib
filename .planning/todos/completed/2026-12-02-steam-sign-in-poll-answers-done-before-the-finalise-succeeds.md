---
created: 2026-12-02T06:00:00.000Z
title: "Steam sign-in: a poll answers done before the finalise succeeds, so the window can be told done and then error"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (poll_qr, poll_credentials, finalize_in_background)
severity: medium
platform: any
ready: code
---

## Problem

A poll marks the QR or credential state `done` before finalisation has succeeded, and answers `done` with no
username. When the finalise then fails (superseded), the background owner flips the state to `error`, so the
renderer can be told `done` and then `error`.

Recorded by the 90-05 oracle (`signin_credentials--guard-submit-overlapping-poll`, every `*-done-without-username-first`)
and copied as recorded by 90-11 (D-18).

## If it ever matters

Answer `waiting` until the finalise settles, and move the state to `done` only with the username. The window's
2 s poll interval makes the extra round trip cheap.

## Resolution (2026-12-03)

A poll now answers `done` only once the sign-in is committed and its finalise has settled, and always with the username. Quick 261203-chx, commits 3dce40309 and 1df42bf2a (the tests, then the fix), with 7bf6a3645 and 2240169c7 for the token write bound.

The fix note in this todo was not enough on its own: answering a plain `waiting` until the finalise settles would have broken sign-in. The window used the early `done` without a username as its only sign that the user approved: it stopped its 110 s QR refresh (a newer start supersedes the sign-in that is finishing, so the token is deleted or the username never arrives), showed "QR scanned. Completing sign-in..." and "Approved. Completing sign-in...", and for credentials hid the code form. So the poll answers `waiting` with `approved: true` while the finalise runs, one optional field added to the two poll replies (`native.ts`, `nativeChannels.json`, the IPC snapshot), and the window reads it. The session state stays `waiting` until `record_if_live` writes `done` with the username or `error`.

The todo missed two more ways the window could hang. The finalise was not bounded: the token write had no bound (reads of the Keychain have 45 s, writes none), so a store that never answered left the window on "Completing sign-in..." for ever. It has `TOKEN_WRITE_BOUND_MS` (300 s) now, the sign-in then ends as a refused write does, and a write that lands later is deleted again. And a persona with an empty name (the CM client reads the name with protobuf's empty default) made `done` carry an empty username, which the window waits on for ever; an empty name is no name now.

Evidence (run on Windows, `gamelib-steamsvc` with `-j 2`; baseline before this quick: 162 passed, 0 failed). Before the fixes the new and changed tests failed for the planned reasons: `a_poll_answers_done_only_once_the_sign_in_has_settled` ("QR poll: the poll that read done answered {\"status\":\"done\"}"), the two golden replays ("the reply was {\"status\":\"done\"}, the recording says {\"approved\":true,\"status\":\"waiting\"}"), `a_token_write_that_never_answers_ends_the_sign_in` ("QR poll: the poll at the bound answered {\"approved\":true,\"status\":\"waiting\"}"), `a_persona_without_a_name_signs_in_with_the_account_name` ("the poll after the finalise answered {\"status\":\"done\",\"username\":\"\"}"), the sign-out replay ("signin_credentials--poll-without-start step 2: the reply was {\"status\":\"error\"}, the recording says {\"status\":\"waiting\"}"), the failed-start replay ("the call order was [steamcm_signin_credentials_start], the recording says [steamcm_signin_credentials_start, steamcm_signin_cancel]"), and 5 of 25 window cases in `steamLoginPollLifecycle` ("Unable to find an element with the text: QR scanned. Completing sign-in..."). After: the whole crate 166 passed with 0 failed, the shell's `steamsvc_dispatch` tests 49 passed, the four sign-in window test files 65 passed (63 at baseline), the three TS oracle manifest suites 9 passed, `check:ipc-contract`, `codecheck`, `cargo fmt`, clippy (0 warnings) and prettier clean, and the only golden files changed are the three `deltas.json` (no recorded case, no `MANIFEST.json`).

Owed, not run: a real sign-in in the running app, by QR and by phone approval, on any OS, and a real Keychain, Credential Manager or Secret Service that does not answer the write. The stores in the tests are scripted and the clock is paused.
