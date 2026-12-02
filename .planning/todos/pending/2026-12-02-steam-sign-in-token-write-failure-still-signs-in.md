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
