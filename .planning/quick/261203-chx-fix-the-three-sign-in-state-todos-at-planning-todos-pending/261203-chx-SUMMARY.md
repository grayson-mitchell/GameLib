---
phase: quick-261203-chx
plan: 01
subsystem: steamsvc sign-in (QR, credentials, sign-out) and the Steam login window
tags: [steam, sign-in, rust, tauri, ipc, golden-deltas]
requires:
  - quick-261203-7fx
  - quick-261203-a4k
  - quick-261203-a4l
  - quick-261203-chw
provides:
  - "QR and credential polls answer done only with the username, once the finalise settled; waiting with approved while it runs"
  - "TOKEN_WRITE_BOUND_MS: a token store that never answers ends the sign-in, and a late write is deleted again"
  - "sign-out resets both session states to waiting; a failed start cancels the flow its reply named"
affects:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs
  - src/frontend/screens/Login/components/SteamLogin/index.tsx
key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/signin_finalise_settles.rs
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signout/deltas.json
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/signin.rs
    - src-tauri/crates/gamelib-steamsvc/tests/signin_harness/mod.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_qr.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signin_credentials.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_signout.rs
    - src-tauri/crates/gamelib-steamsvc/tests/signin_superseded_poll.rs
    - src-tauri/crates/gamelib-steamsvc/tests/signin_token_store_failure.rs
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_qr/deltas.json
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/signin_credentials/deltas.json
    - src-tauri/src/steamsvc_dispatch.rs
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/frontend/screens/Login/components/SteamLogin/index.tsx
    - src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx
decisions:
  - "A poll that read done answers waiting with approved: true, never a plain waiting: the window uses it to stop its 110 s QR refresh and to show the completing text"
  - "The session state stays waiting while the finalise runs; only record_if_live writes done (with the username) or error"
  - "finalize() answers whether it was the first caller, read in the same hold of the slot lock that stores the memo, because the state flip no longer keeps two polls from both starting it"
  - "The token write is awaited by reference under a timeout and handed to spawn_detached when the bound passes, so it is never dropped"
status: complete
commits: 7
plan_head_before: cef5a597dc702e300f6c603a9c4b0a6ded25e802
plan_head_after: 567f9ef320a16fabb8e9ab7119d8435b04898216
completed: 2026-12-03
---

# Phase quick-261203-chx Plan 01: Three Steam sign-in state todos Summary

The window is told a Steam sign-in is done once, when it is true and with a username it can show. While the finalise runs a poll says `waiting` with `approved: true`. A token store that never answers ends the sign-in after 300 s, and no sign-in state or flow is left over after a sign-out or a failed start.

## Commits (7, on main)

| Step | Commit | Message |
|------|--------|---------|
| T1 RED | 3dce40309 | test: pin that a Steam sign-in poll says done only once the sign-in has settled |
| T1 GREEN | 1df42bf2a | fix: a Steam sign-in poll answers done only with the signed-in account (Rust, wire and window in one commit) |
| T2 RED | 2240169c7 | test: pin a Steam sign-in whose token store never answers |
| T2 GREEN | 7bf6a3645 | fix: a Steam sign-in does not wait for ever on the token store |
| T3 RED | 8c13f6e09 | test: pin the credential state after a sign-out and the cancel of a failed start's flow |
| T3 GREEN | f0c32772a | fix: a Steam sign-out resets both states and a failed start cancels its flow |
| docs | 567f9ef32 | docs: close the three Steam sign-in state todos |

## What changed

- **Poll contract** (`signin.rs`): `QrReply` and `CredentialReply` carry `approved: bool`; `to_wire` writes `"approved": true` only when set. `poll_qr` and `poll_credentials` leave the state `waiting` on a `done` read, start the finalise after the lock is released, and answer `waiting` with `approved`. `finalize` also answers whether it was the first caller. `qr_last_logged` keeps the flow's own word (`done`).
- **Wire and window**: `native.ts`, `nativeChannels.json` and the generated IPC snapshot name `approved?: true` on `steamPollQR` and `steamPollCredential`. In `SteamLogin/index.tsx` `done` finishes the sign-in with `poll.username`, and `waiting` with `poll.approved` clears the QR refresh timer, shows the completing text and keeps polling. No text, layout or other branch changed.
- **Token write bound**: `TOKEN_WRITE_BOUND_MS` (300 000) in `run_finalize`. Past it the outcome is `Err(TokenFailure::Timeout)` and the existing refused-write path answers (error line, `NotSaved` once, `error` / `expired`). The write is handed to `spawn_detached` and when it lands confirmed its token is deleted (`take_back_token`, shared with the superseded-finalise delete).
- **Empty persona name** is no name: the account name (or `FALLBACK_USERNAME`) stays.
- **Sign-out** resets both states to `waiting`. **Failed start** (credential start with an unusable status, QR start with a flow id and no challenge) cancels the flow by id.
- **Goldens**: no recorded case and no `MANIFEST.json` moved. Three `deltas.json` (one new, `signout/deltas.json`); expectations are derived from the recordings by shared rules in `signin_harness` (`approved_poll_case`, `signed_out_credential_case`, `signed_out_case`, `cancel_failed_start_flow`), and `check_documented_deltas` replaced the three copies of the delta-table test.

## Tests run (real results)

Baselines before any change (this Windows machine, HEAD cef5a597d, after 261203-chw): crate 162 passed / 0 failed, clippy 0 warnings, window 4 files 63 passed.

| Check | Result |
|-------|--------|
| `cargo test -j 2 -p gamelib-steamsvc --no-fail-fast` | 166 passed, 0 failed (162 + 3 in `signin_finalise_settles` + 1 `golden_signout` delta check) |
| `signin_finalise_settles` 3, `signin_superseded_poll` 10, `signin_token_store_failure` 7, `golden_signin_qr` 4, `golden_signin_credentials` 5, `golden_signout` 7 | all passed |
| `cargo test -j 2 --bin gamelib-shell steamsvc_dispatch` | 49 passed, 0 failed |
| jest `steamLoginPollLifecycle` + `steamLoginQrRotation` + `steamLoginWindowChrome` + `steamCreateAccountLink` (`--testTimeout=60000`) | 65 passed, 0 failed (63 at baseline + 2 new) |
| jest oracle manifest suites `steamSvcSignInQr`, `steamSvcSignInCredentials`, `steamSvcSignout` | 9 passed, 0 failed |
| `pnpm -s check:ipc-contract`, `pnpm codecheck` | exit 0 |
| `cargo fmt -p gamelib-steamsvc --check`, `rustfmt --check --edition 2021 src/steamsvc_dispatch.rs` | exit 0 |
| `cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets` | 0 warnings |
| `npx prettier --check` over the four paths it sees | clean |
| eslint over the login window and `native.ts` | 0 errors, the 4 baseline warnings |
| `pnpm -s planning-gates` | 12/12 passed |
| golden files in the seven commits | exactly the three `deltas.json` |

`graphify update .` was started last; see the report for its result.

## RED evidence (each quoted from the run before its fix)

Task 1, Rust:
- `a_poll_answers_done_only_once_the_sign_in_has_settled`: `QR poll: the poll that read done answered {"status":"done"}`; `QR poll: the state was SessionState { status: Done, username: None }`; `QR poll: the second poll answered {"status":"done"}`; the same for the credential poll.
- `golden_signin_qr`: `signin_qr--done-clears-credentials-missing step 1 (pollQRLogin): the reply was {"status":"done"}, the recording says {"approved":true,"status":"waiting"}`, and for `done-without-username-first` the state was `qr: done`, the recording says `waiting`.
- `golden_signin_credentials`: `signin_credentials--guard-required-approve-only step 2 (pollCredentialLogin): the reply was {"status":"done"}, the recording says {"approved":true,"status":"waiting"}`; `overlapping-polls-finalise-once`: `[{"status":"done"},{"status":"done"}]` against two approved replies.
- `signin_superseded_poll` (2 tests), `signin_token_store_failure` (3 tests): `left: Object {"status": String("done")}`, `right: Object {"approved": Bool(true), "status": String("waiting")}`; `QR poll: the window heard [done, error], expected [approved waiting, error]`.

Task 1, window (`steamLoginPollLifecycle`, 5 failed of 25 on the unfixed source): `Unable to find an element with the text: QR scanned. Completing sign-in...` (the auto-refresh case and the new QR failure case), `Unable to find an element with the text: Approved. Completing sign-in...` (the approval-view case and the new credential failure case), and the credentials approval case found the code input where the approved state was expected.

Task 2: `QR poll: the poll at the bound answered {"approved":true,"status":"waiting"}`, `QR poll: the notices were []`, `QR poll: keyring delete: recorded at 300000 ms, but the Rust never made it` (same for the credential poll; `guard submit: the submit was still pending at the bound`); `the poll after the finalise answered {"status":"done","username":""}` and `userData.username was Some(String(""))`.

Task 3: `signin_credentials--poll-without-start step 2 (pollCredentialLogin): the reply was {"status":"error"}, the recording says {"status":"waiting"}`; `signin_credentials--signout-before-userdata step 4: the reply was {"status":"error"}, the recording says {"status":"waiting"}`; `signin_credentials--start-error step 2: the call order was ["steamcm_signin_credentials_start"], the recording says ["steamcm_signin_credentials_start", "steamcm_signin_cancel"]`; `signin_qr--start-no-flow step 1`: the same for `steamcm_signin_qr_start`; the six `signout` cases: `the result was {"after":{... "cred":{"status":"error"} ...` against `waiting`.

## Check against chw

`sign_out` still calls `policy.sign_out_fence()` first, before any await, and `run_finalize` still calls `policy.note_signed_in()` after the commit and before `SignedIn`. Neither path changed in this quick, so chw's `signed_out` marker is set and cleared as before. The crate baseline was 162 / 0 after chw and every chw test is still green.

## Deviations from Plan

1. **[Rule 1 - Bug in my own test] Task 1 RED commit** left `the_token_is_written_before_the_persona_logon_that_carries_it` replaying the recorded case instead of the derived one (a text replace in my edit script silently matched nothing). It failed on the unfixed source for the wrong reason and was found when the fix went green. Fixed in the Task 1 fix commit 1df42bf2a (`golden_signin_qr.rs`, one line).
2. **Sign-out rule ends on a credential start only.** The plan says "until a start step". A QR start does not touch the credential state in the Rust (`begin_attempt(Family::Qr)`), while the recorded TypeScript left `cred` at `error` across it, so ending the rule at a QR start would mis-derive. No recorded case has a start after a logout, so the derived steps are exactly the plan's.
3. **The log line of the superseded delete** now reads "the token of a sign-in that did not complete could not be removed" because the one step is shared with the late-write delete. No test reads it.
4. **`check_documented_deltas` takes `derive(case, all)`** and `Delta` carries `quicks: &[&str]`; both goldens' `replayed_case` gained an `all` argument for the cancel derivation. As the plan described, in a slightly different shape (a closure over two arguments).

Nothing else differs. The plan's step tables for the goldens matched the derived steps on the first run.

## Known Stubs

None.

## Threat Flags

None. `approved` is a constant `true`; the new log lines are fixed words, and the log capture of the new test finds neither the token, the account names, the password nor the guard code.

## Owed, not run

- A real sign-in in the running app, by QR and by phone approval, on any OS.
- A real Keychain, Credential Manager or Secret Service that does not answer the write (the stores here are scripted and the clock is paused).
- The credential start with an unknown status cannot be reached by today's CM client, so that arm is covered by the golden rule only.

## Self-Check: PASSED

- All seven commits found with `git log --grep quick-261203-chx` (3dce40309, 1df42bf2a, 2240169c7, 7bf6a3645, 8c13f6e09, f0c32772a, 567f9ef32).
- `signin_finalise_settles.rs` and `signout/deltas.json` exist; the three todos are in `completed/` with a `## Resolution (2026-12-03)` and none is left in `pending/`.
