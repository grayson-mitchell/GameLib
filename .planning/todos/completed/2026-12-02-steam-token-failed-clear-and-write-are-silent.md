---
created: 2026-12-02T05:00:00.000Z
title: "Steam token store: a failed Keychain delete or write is silent to its caller, so a signed-out session can come back"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/token.rs (CachedToken::clear, CachedToken::write)
  - src/backend/sidecar/keyringTokenStore.ts (clearToken, setToken: the TS original)
severity: medium
platform: any
ready: code
---

## Problem

`CachedToken::clear()` and `CachedToken::write()` return nothing, as the TS `clearToken()` / `setToken()` did.
When the Keychain delete rejects, the cache is left invalidated and one warning is logged, but the caller (the
sign-out path) cannot tell: sign-out looks successful, and the next read returns the token that is still stored.
A signed-out session can come back. A failed write is silent the same way.

Recorded by the 90-01 oracle (`token--failed-clear-leaves-invalidated`, `token--failed-write-leaves-invalidated`)
and copied as recorded by 90-07 (D-18): the port must not change behaviour inside a golden diff.

## Why it is parked

It is the documented totality design (every method resolves; a failure is a fixed-text warning), and the goldens
pin the cache state after a failure, not the return value, so the fix does not change a recorded step.

## If it ever matters

Return the source's `Result<(), TokenFailure>` from `clear` and `write`, and have sign-out surface a
"could not remove the stored sign-in" notice instead of reporting success. The golden replays and the call-count
tests in `tests/token_source.rs` would need no edit beyond ignoring the new return value.

## Resolution (2026-12-03)

Fixed in quick 261203-a4l (fix commits `97b68280c` for the delete half and `b991a41f0` for the write half;
`token.rs`, `signin.rs`, `ports.rs`, `steamsvc_dispatch.rs`). `CachedToken::write` and `CachedToken::clear` now answer
the source's own `Result<(), TokenFailure>`, and all three callers in `signin.rs` act on it: the sign-out, the
superseded finalise's delete, and the finalise's write. A sign-out whose delete fails still completes (`isLoggedIn`,
`userData` and `credentialsMissing` are cleared and one `SignedOut` is sent, as `signout--clear-token-fails` records),
and the user then sees one dialog saying the saved sign-in is still on this computer and how to remove it. The notice
travels through a new required method, `SignInSink::token_notice`, because the background finalise has no return value
that could reach the shell; the shell turns it into the `showDialog` push the renderer already handles.

Where this todo was not exact: the leftover token was not used on its own. Every reader asks `isLoggedIn` first
(`SessionPolicy::acquire_inner`, `probe_credential_presence`), and the sign-out clears that key even when the delete
failed. A signed-out session could come back only through the other todo: sign out of account A with a failed delete,
then sign in as B with a failed write. What a failed delete left on its own was a live credential on the computer that
the user had been told was gone. Humble's two slots have their own store with the same silence (`keyringTokenStore.ts`,
no Steam caller left); this did not touch them.

Evidence (run on Windows, `gamelib-steamsvc` with `-j 2`). Before the fix: `signin_token_store_failure` (2 tests, the
newer-start row is a control that already passes) failed with "the notices were [], expected [NotRemoved]"; the replays
`signout--clear-token-fails` and `signin_credentials--poll-without-start` (both record a rejected delete) failed with
"the token notices were [], the recording's keyring entries say [NotRemoved]"; the shell test
`a_sign_out_whose_token_delete_fails_still_signs_out_and_shows_one_dialog` saw no push, and
`each_token_notice_is_an_error_dialog_in_the_catalogue_s_words` saw the sentinel instead of the body text. After: the
whole crate is 156 passed, 0 failed (149 before the work; 7 new tests in `signin_token_store_failure`), the shell's
`steamsvc_dispatch` tests are 49 passed (47 before), `lintTranslations.test.ts` and `i18nParserConfig.test.ts` are 38
passed, `pnpm i18n --fail-on-update` exits 0, and pinned clippy (1.99.1) has the same 22 warnings, all in
`gamelib-shell` and none from this work, as before it.

Owed, not run: a real Keychain, Credential Manager or Secret Service refusing a delete in the running app, on any OS,
and the look of the dialog over the sign-in window. The refusals in the tests come from scripted stores.
