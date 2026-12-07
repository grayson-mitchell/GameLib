---
created: 2026-12-02T06:00:00.000Z
title: "Steam sign-in: a failed refresh-token write is swallowed and the sign-in goes on with no token stored"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/signin.rs (run_finalize)
  - src-tauri/crates/gamelib-steamsvc/src/token.rs (CachedToken::write)
severity: medium
platform: any
ready: code
---

## Problem

`CachedToken::write` swallows a failed keyring write, so the finalise goes on: `isLoggedIn: true`, a `SignedIn`
change and a username, with no token stored. The next boot finds a signed-in account with no token and latches
`credentialsMissing`.

Recorded by the 90-05 oracle (`signin_qr--token-write-fails-still-signs-in`) and copied as recorded by 90-11 (D-18).
Same root as `2026-12-02-steam-token-failed-clear-and-write-are-silent.md` (90-07), seen from the sign-in side.

## If it ever matters

Have `write` report whether the source confirmed it, and fail the finalise (no `isLoggedIn`, an error to the window)
when it did not.

## Resolution (2026-12-03)

Fixed in quick 261203-a4l (fix commit `b991a41f0`, `SignIn::run_finalize` in `signin.rs`, on top of `97b68280c`, which
made `CachedToken::write` and `clear` answer the store's result). A sign-in whose token write the store did not confirm
is not a sign-in: no `isLoggedIn`, no `credentialsMissing` delete, no `SignedIn`, no epoch bump, no CM logon, no
`userData`, nothing cached. The session state settles on `error`, so the window is told `error`, and the user sees one
dialog saying why. That holds on all four ways a sign-in finishes: the QR poll, the credential poll, the credential
start that settles, and the guard submit (a table test runs each one). An account that was already signed in keeps its
config document and its stored token as they were. A failed write deletes nothing: it stored nothing, and the slot may
hold an earlier account's token or a newer attempt's, so the superseded finalise now deletes only after a write that
landed. A shutdown that has begun refuses the write too, so an exit during a sign-in no longer leaves a signed-in
account with no token for the next boot.

The recorded case `signin_qr--token-write-fails-still-signs-in` is kept as the TypeScript wrote it. The difference is
named in `signin_qr/deltas.json`, and the replay derives its expected steps 1, 2 and 3 from recordings (the last poll
of `signin_qr--flow-error-status` supplies the `error` answer and state). A poll still answers `done` once before the
finalise settles, so the window is told `done` with no username and then `error`; that is the open todo
`2026-12-02-steam-sign-in-poll-answers-done-before-the-finalise-succeeds`, left as it is.

Evidence (run on Windows, `gamelib-steamsvc` with `-j 2`). Before the fix, the five new tests of
`signin_token_store_failure` failed (the table showed every row signing in: QR poll answered `done` with a username,
the credential start that settles answered `done`, the guard submit answered `done`, each with `config.set:isLoggedIn`,
`noteSignInSucceeded` and `steamcm_session_acquire` after the refused `keyring_set`, and no notice), and the delta
replay failed at steps 1, 2 and 3 ("the call order was [... config.set:isLoggedIn ... steamcm_session_acquire,
config.set:userData], the recording says [steamcm_signin_status, keyring_set]"). After: `signin_token_store_failure` 7
passed, `golden_signin_qr` 4 passed, `golden_signin_credentials` 5, `golden_signout` 6, `golden_token` 1,
`token_source` 17, the whole crate 156 passed with 0 failed, the two TS oracle manifest suites
(`steamSvcSignInQr`, `steamSvcSignout`) 6 passed, and the only file changed under `tests/fixtures/golden` is
`signin_qr/deltas.json`.

Owed, not run: a real Keychain, Credential Manager or Secret Service refusing a write in the running app, on any OS,
and the look of the dialog over the sign-in window. The refusals in the tests come from scripted stores.
